# Entry `VWT-07` — Stealth Out-of-Repo Mode (`project-overrides`, `PROP-074`) & All-6-Agent Delivery (`PROP-076`)

- **Milestone:** M4 (Stealth Mode & All-6-Agent Delivery) · **Wave:** 5 · **Depends on:** `VWT-06`
- **Live `specmark` Anchor (Waves 1–5):** `spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS` (upgraded to `PROP-074#STEALTH-OVERRIDE-BINDING` in `VWT-08`)
- **Owned Write Area (Verified Against `HEAD b63012295` — Gate F P0-4 & P1-3):**
  - `crates/vibe-workspace/src/user_project/bindings.rs` (new — SINGLE shared `OverrideBindings` / `Binding` / `Mapping` parser with `#[serde(default, skip_serializing_if = "Option::is_none")] pub stealth: Option<bool>`)
  - `crates/vibe-workspace/src/user_project/stealth.rs` (new — stealth binding resolution + `<git-common-dir>/info/exclude` + `--show-toplevel` safe local redirect materializer)
  - `crates/vibe-workspace/src/user_project.rs` (expose `pub mod bindings; pub mod stealth;`, currently 419 LOC — keep ≤ 600 LOC)
  - `crates/vibe-workspace/src/where_ctx/layers.rs` (consume shared `user_project::bindings` instead of duplicate `#[serde(deny_unknown_fields)]` struct! Gate F P0-4)
  - `crates/vibe-cli/src/cli/user.rs` (add `--stealth` to existing `override init` alongside existing `--alias` / `--path`, add `override materialize-local`)
  - `crates/vibe-cli/src/commands/user_override.rs` (consume shared `user_project::bindings`, support `--stealth` without target `vibe.toml`, AND add stealth identity fallback in `select()` so `status`/`enable`/`disable` also work on stealth repos with zero `vibe.toml`!)
  - `crates/vibe-cli/src/commands/wt_exec.rs` (new — `ExecAgent` wrapping closed-6 `HarnessKind` + `Gemini` without altering `HarnessKind` doctests! Gate F P1-3)
  - `crates/vibe-cli/src/cli/{wt.rs, mcp_inventory_tests.rs}` & `crates/vibe-cli/src/commands/wt.rs` (wire `vibe wt exec <agent> -- [args...]` and add `wt exec` rule in `mcp_inventory_tests.rs`!)

## Exact Scope & API Contract
1. **Unified `override-bindings.toml` Model (`user_project/bindings.rs`, Gate F P0-4):**
   - Extract ONE shared schema-1/2 `OverrideBindings` parser used by BOTH `vibe-cli/src/commands/user_override.rs` AND `vibe-workspace/src/where_ctx/layers.rs`, preserving `#[serde(deny_unknown_fields)]` while adding optional `#[serde(default, skip_serializing_if = "Option::is_none")] pub stealth: Option<bool>` on `Mapping` (100% backwards-compatible with existing bindings!).
2. **Stealth `project-overrides` Without Target `vibe.toml` (`PROP-074`):**
   - `vibe user override init --stealth [--path <dir>] [--alias <label>]`:
     - Resolves canonical `git rev-parse --git-common-dir` (working on BOTH normal clones AND `.bare/` + worktrees!) WITHOUT requiring `vibe.toml` in the target repo!
     - Allocates/binds `~/.vibe/project-overrides/<32-hex-id>/` with a valid minimal VibeVM project (`vibe.toml`, `vibevm/vibespecs/boot/`) and records `stealth = true` in `override-bindings.toml`.
     - `vibe user override status/enable/disable` also fall back to stealth Git binding resolution when no `vibe.toml` is present!
3. **Tier A — Zero-Trace Launch Delivery for All 6+1 Agents (`vibe wt exec <agent> [--worktree <branch|path>] [--dry-run] [--json] -- [args...]`):**
   - **Keep `vibe_workspace::system_prompt::HarnessKind` CLOSED at 6** (`Claude`, `Codex`, `Qwen`, `OpenCode`, `Pi`, `Hermes` — preserves `harness.rs:60-62` compiled doctests!). Define `ExecAgent` in `wt_exec.rs` wrapping `HarnessKind` + `Gemini`.
   - Resolves boot instructions from either in-repo `vibe.toml` OR bound stealth `project-overrides/<id>` (`~/.vibe/project-overrides/<id>/vibevm/vibespecs/boot/{SYSTEM.md, AGENT-LANE.md}`).
   - Builds each harness's native `PROP-076` launch invocation (Claude `--append-system-prompt-file`, Codex `-c model_instructions_file=...`, Qwen `QWEN_SYSTEM_IDENTITY_MD`, OpenCode `OPENCODE_CONFIG_CONTENT` + `--standalone`, Pi `--append-system-prompt`, Hermes explicit carrier/status, Gemini carrier) with **ZERO files written into the target Git repo**!
   - `--dry-run --json` prints exact `(agent, program, argv, env_overrides, carrier_path, mode)` for deterministic automated verification across all 7 harnesses.
4. **Tier B — Safe Local-Fallback Redirects (`vibe user override materialize-local [--path <dir>] [--remove]`):**
   - **`.bare/` vs Worktree Split (Gate F P1-3):**
     - Exclude block (`# BEGIN VIBE STEALTH EXCLUDE` .. `# END VIBE STEALTH EXCLUDE`) goes into `<git-common-dir>/info/exclude` (NEVER touches tracked `.gitignore`!).
     - Untracked local pointer files (`CLAUDE.local.md`, `AGENTS.override.md`, and untracked-only `AGENTS.md`/`QWEN.md`/`GEMINI.md` checked via `git ls-files --error-unmatch`) go into `git rev-parse --show-toplevel` (refusing cleanly with actionable message if invoked directly inside a bare `.bare/` dir with no worktree!).
   - Never modifies any git-tracked `AGENTS.md`/`QWEN.md`/`GEMINI.md`; reports `skipped_tracked` explicitly so `git status` stays 100% clean.
   - `--remove` deletes only Vibe-managed local redirect files and removes the managed exclude block.
5. **Discipline:** Every file ≤ 600 LOC, zero `.unwrap()`/`.expect()` in non-test `src/`, `mcp_inventory_tests` green.

## Verification (Fail-Before / Pass-After)
- `rustfmt --edition 2024 --check` on all touched files
- `bash tools/cargo-test-ran.sh -p vibe-workspace -p vibe-cli` (including full stealth E2E on normal AND `.bare/` + 2-worktree repos with a tracked `AGENTS.md`: verify `git status --porcelain` is EMPTY after `override init --stealth`, `where_ctx/layers.rs` parses `stealth = true` cleanly, `vibe wt exec <agent> --dry-run --json` passes for all 7 harnesses, and `materialize-local` hides local files via `info/exclude` while leaving tracked `AGENTS.md` byte-identical!)
- `cargo xtask specmap && cargo xtask specmap --check && cargo xtask fs-guard check && cargo xtask conform check` (0 new findings)
