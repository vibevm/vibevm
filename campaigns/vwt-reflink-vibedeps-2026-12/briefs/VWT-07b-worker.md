##subagent-quiet-clause

You are the bounded Mode 3 Executor for **`VWT-07b`** (Tier A Zero-Trace All-6+1-Agent Launch Delivery: `vibe wt exec <claude|codex|qwen|opencode|pi|hermes|gemini>`) working inside `/data/orca/workspaces/vibevm/vibevm-builder-8` (branch `vwt/VWT-07b`, cleanly synced to `main` after `VWT-06` + `VWT-07a`).

Follow `##subagent-quiet-clause`: do NOT run the 145k full session boot or read unrelated docs. Read ONLY:
1. `/data/git/vibevm/campaigns/vwt-reflink-vibedeps-2026-12/entries/VWT-07.md`
2. `crates/vibe-workspace/src/system_prompt.rs`, `crates/vibe-workspace/src/system_prompt/harness.rs`, and the existing launch-carrier / `vibe agent` modules under `crates/vibe-workspace/src/system_prompt/` (and `crates/vibe-cli/src/commands/agent*` if present)
3. `crates/vibe-workspace/src/user_project/stealth.rs` (just landed in `VWT-07a`!)
4. `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`
5. `crates/vibe-cli/src/commands/wt.rs`

### Owned Write Area (strictly inside your worktree!)
- `crates/vibe-cli/src/commands/wt_exec.rs` (new — `ExecAgent` wrapping closed-6 `HarnessKind` + `Gemini`, carrier builder, `--dry-run --json` output, and direct process launch!)
- `crates/vibe-cli/src/cli/wt.rs` (add `Exec` subcommand to `WtCommand` — or split into `vibe-cli/src/cli/wt.rs` keeping ≤ 600 LOC)
- `crates/vibe-cli/src/commands/wt.rs` & `crates/vibe-cli/src/commands/mod.rs` (dispatch `WtCommand::Exec` to `wt_exec`)
- `crates/vibe-cli/src/cli/mcp_inventory_tests.rs` (add `rule("wt exec", InteractiveTuiOrShell)` if needed so `mcp_inventory_tests` stays 100% green with zero dead rules!)
- `crates/vibe-cli/tests/cli_wt_exec.rs` (new comprehensive E2E test suite!)
- **CRITICAL INVARIANT (Gate F P1-3):** Do **NOT** modify `vibe_workspace::system_prompt::HarnessKind`! `HarnessKind` is closed at 6 variants (`Claude`, `Codex`, `Qwen`, `OpenCode`, `Pi`, `Hermes`) with compiled doctests asserting `HarnessKind::parse("gemini") == None` and `HarnessKind::ALL.len() == 6`. Wrap it cleanly in `ExecAgent` inside `wt_exec.rs` (`ExecAgent::Native(HarnessKind)` | `ExecAgent::Gemini`)!

### Exact Functional Requirements
1. **CLI Surface (`vibe wt exec <AGENT> [--worktree <BRANCH_OR_PATH>] [--dry-run] [--json] [-- <ARGS>...]`):**
   - `<AGENT>` accepts (case-insensitive): `claude`, `codex`, `qwen`, `opencode`, `pi`, `hermes`, `gemini` (plus common aliases `claude-code`, `qwen-code`).
   - `--worktree <BRANCH_OR_PATH>` (optional): resolves target worktree via `vibe-wt` (defaults to current directory / current worktree).
   - `--dry-run` + `--json`: prints deterministic JSON plan `{ "agent", "program", "argv", "env_overrides", "carrier_path", "source_kind", "delivery_mode", "target_dir" }` without spawning the external agent process!
2. **Boot Instruction Resolution (Zero-Trace!):**
   - Resolves boot instructions in priority order without writing ANY file into the target Git repository:
     1. **In-repo VibeVM project** (`<target>/vibe.toml` present): uses `<target>/vibevm/vibespecs/boot/SYSTEM.md` if present, else `AGENT-LANE.md`, else `STATIC.xml`/`STATIC.md`/`INDEX.md`.
     2. **Stealth `project-overrides/<id>`** (no `vibe.toml` in target repo): resolves via `vibe_workspace::user_project::stealth` (using the user's `VIBE_SETTINGS` / `~/.vibe` settings root!) to `~/.vibe/project-overrides/<id>/vibevm/vibespecs/boot/{SYSTEM.md, AGENT-LANE.md, ...}`!
     3. If neither exists, refuses with an actionable error citing `spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS` telling the user to run `vibe init` or `vibe user override init --stealth`.
3. **All-6+1-Agent Launch Carriers (`PROP-076`, ZERO files written inside target Git repo!):**
   - Reuse existing `PROP-076` carrier conventions from `vibe-workspace/src/system_prompt/` (inspect the exact flags/env vars in `crates/vibe-workspace/src/system_prompt/` so they stay 100% consistent!):
     - `claude`: `claude --append-system-prompt-file <carrier_path> [extra_args...]`
     - `codex`: `codex -c model_instructions_file="<carrier_path>" [extra_args...]`
     - `qwen`: `qwen [extra_args...]` with env `QWEN_SYSTEM_IDENTITY_MD=<carrier_path>`
     - `opencode`: `opencode --standalone [extra_args...]` with env `OPENCODE_CONFIG_CONTENT={"instructions":["<carrier_path>"]}` (or matching existing `PROP-076` exact JSON shape!)
     - `pi`: `pi --append-system-prompt <carrier_path> [extra_args...]`
     - `hermes`: `hermes [extra_args...]` with explicit carrier env / documented delivery mode consistent with `PROP-076` (and clear `delivery_mode` field in JSON output; never silently dropping the carrier path!)
     - `gemini`: `gemini [extra_args...]` with env `GEMINI_SYSTEM_MD=<carrier_path>` (or matching Gemini CLI system prompt file env)
   - When NOT `--dry-run`, spawns `<program>` with `.current_dir(&target_dir)`, scrubbed `INHERITED_GIT_PATH_VARS`, applied `env_overrides`, inherited stdio, and propagates exit code!

### Strict Quality & Discipline Rules
- Cite live baseline anchor `spec://org.vibevm.core/vibevm/common/PROP-076#SYS-HARNESS-DELIVERY` in `specmark::scope!`.
- Every new `thiserror::Error` variant MUST cite a `spec://` URI + fix hint.
- EVERY touched `src/**/*.rs` file MUST be ≤ 600 lines!
- Zero `.unwrap()` / `.expect()` in non-test `src/`.
- Skip `cargo xtask specmap` inside the worktree (leave `vibedeps/` and `specmap.json` untouched — coordinator runs `specmap` on `/data/git/vibevm` after integrating!).
- Zero `Co-authored-by` / AI attribution in your commit!
- Commit cleanly on `vwt/VWT-07b` in `/data/orca/workspaces/vibevm/vibevm-builder-8` (do NOT push!).

### Mandatory Verification Before Reporting `worker_done`
1. `rustfmt --edition 2024 --check` on all touched `.rs` files
2. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory_tests`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_exec` (must witness: all 7 agents `claude`, `codex`, `qwen`, `opencode`, `pi`, `hermes`, `gemini` via `--dry-run --json` against BOTH an in-repo VibeVM project AND a stealth `.bare/` + worktree repo with zero `vibe.toml` — asserting `git status --porcelain` is EMPTY and every agent gets the exact `carrier_path` from `~/.vibe/project-overrides/<id>/...`!)
4. `cargo xtask fs-guard check && cargo xtask conform check` (0 new findings!)
5. Commit cleanly on `vwt/VWT-07b` (no `Co-authored-by`) and report commit SHA, touched files + line counts, and exact test results.
