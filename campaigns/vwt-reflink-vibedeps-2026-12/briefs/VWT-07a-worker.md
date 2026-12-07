##subagent-quiet-clause

You are the bounded Mode 3 Executor for **`VWT-07a`** (Stealth Out-of-Repo `project-overrides`, Unified `override-bindings.toml` Model & Safe `<git-common-dir>/info/exclude` Local Redirects) working inside `/data/orca/workspaces/vibevm/vibevm-builder-9` (branch `vwt/VWT-07a`, cleanly synced to `main` `b7165e059`).

**PARALLELISM NOTE:** `VWT-06` is running concurrently on `vibevm-builder-8` touching `system_prompt/`, `vibe-cli/src/cli/{wt.rs,mod.rs,mcp_inventory_tests.rs}`, and `vibe-cli/src/commands/{wt.rs,mod.rs}`. Your Owned Write Area below is **100% disjoint** from `VWT-06` — NEVER touch those files! (`VWT-07b` will wire `vibe wt exec` after `VWT-06` + `VWT-07a` merge cleanly.)

Follow `##subagent-quiet-clause`: do NOT run the 145k full session boot or read unrelated docs. Read ONLY:
1. `/data/git/vibevm/campaigns/vwt-reflink-vibedeps-2026-12/entries/VWT-07.md`
2. `crates/vibe-workspace/src/user_project.rs`
3. `crates/vibe-workspace/src/where_ctx/layers.rs`
4. `crates/vibe-cli/src/cli/user.rs`
5. `crates/vibe-cli/src/commands/user_override.rs`

### Owned Write Area (strictly inside your worktree!)
- `crates/vibe-workspace/src/user_project/bindings.rs` (new — SINGLE shared `OverrideBindings` / `Binding` / `Mapping` parser!)
- `crates/vibe-workspace/src/user_project/stealth.rs` (new — canonical `git-common-dir` stealth identity + `<git-common-dir>/info/exclude` + `--show-toplevel` safe local redirect materializer!)
- `crates/vibe-workspace/src/user_project.rs` (expose `pub mod bindings; pub mod stealth;`, currently 419 LOC — keep ≤ 600 LOC)
- `crates/vibe-workspace/src/where_ctx/layers.rs` (consume shared `user_project::bindings` instead of duplicate `#[serde(deny_unknown_fields)]` struct!)
- `crates/vibe-cli/src/cli/user.rs` (add `--stealth` to existing `override init` alongside existing `--alias`/`--path`, plus add `override materialize-local [--path <dir>] [--remove]`)
- `crates/vibe-cli/src/commands/user_override.rs` (consume shared `user_project::bindings`, support `init --stealth` without target `vibe.toml`, add stealth identity fallback in `select()` so `status`/`enable`/`disable` work on stealth repos with zero `vibe.toml`, and implement `materialize-local`!)
- `crates/vibe-cli/tests/cli_stealth_override.rs` (new E2E test suite!)
- *(Note: check `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`? Do NOT touch it here if `override materialize-local` is covered by existing `rule("user override", ...)` prefix rule — verify by running `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory_tests`!)*

### Exact Functional Requirements
1. **Single Shared `override-bindings.toml` Model (`crates/vibe-workspace/src/user_project/bindings.rs`):**
   - Extract ONE shared schema-1/2 `OverrideBindings` / `Binding` / `Mapping` parser used by BOTH `crates/vibe-cli/src/commands/user_override.rs` AND `crates/vibe-workspace/src/where_ctx/layers.rs`.
   - Preserve `#[serde(deny_unknown_fields)]`, while adding optional `#[serde(default, skip_serializing_if = "Option::is_none")] pub stealth: Option<bool>` on `Mapping` (100% backwards-compatible with existing `override-bindings.toml` files!).
2. **Stealth Out-of-Repo `project-overrides` (`crates/vibe-workspace/src/user_project/stealth.rs` + `user_override.rs`):**
   - `vibe user override init --stealth [--path <dir>] [--alias <label>]`:
     - Resolves canonical `git rev-parse --git-common-dir` (works on BOTH normal clones AND `.bare/` + linked worktrees!) WITHOUT requiring `vibe.toml` in the target repo!
     - Allocates/binds `~/.vibe/project-overrides/<32-hex-id>/` (respecting `VIBE_SETTINGS` / settings root exactly as `user_override.rs` already does!) with a valid minimal VibeVM project (`vibe.toml`, `vibevm/vibespecs/boot/`) and writes `stealth = true` into `override-bindings.toml`.
     - Leaves **ZERO files** in the target Git repository (`git status --porcelain` stays 100% empty!).
     - Update `user_override.rs::select()` (or add stealth fallback) so `vibe user override status`, `enable`, and `disable` also work cleanly on stealth repos with no `vibe.toml`!
   - Expose clean lookup helper `vibe_workspace::user_project::stealth::resolve_stealth_override_for_path(settings_root, target_path)` so `VWT-07b` (`vibe wt exec`) can locate `~/.vibe/project-overrides/<id>/vibevm/vibespecs/boot/{SYSTEM.md, AGENT-LANE.md}` in one call!
3. **Tier B — Safe Local-Fallback Redirects (`vibe user override materialize-local [--path <dir>] [--remove]`):**
   - **`.bare/` vs Worktree Split:**
     - Exclude block (`# BEGIN VIBE STEALTH EXCLUDE` .. `# END VIBE STEALTH EXCLUDE`) is written to `<git-common-dir>/info/exclude` (NEVER touches tracked `.gitignore`!).
     - Untracked local pointer files (`CLAUDE.local.md`, `AGENTS.override.md`, and untracked-only `AGENTS.md`/`QWEN.md`/`GEMINI.md` checked via `git ls-files --error-unmatch`) are written to `git rev-parse --show-toplevel` (refusing cleanly with actionable message if invoked directly inside a bare `.bare/` dir with no working tree!).
     - NEVER modifies or overwrites any Git-tracked `AGENTS.md`, `QWEN.md`, or `GEMINI.md` — reports them as `skipped_tracked` while keeping `git status --porcelain` 100% clean!
     - `--remove` cleanly deletes ONLY Vibe-managed local redirect files (identified by a managed header marker!) and removes the managed block from `<git-common-dir>/info/exclude`.

### Strict Quality & Discipline Rules
- Cite live baseline anchor `spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS` in `specmark::scope!`.
- Every new `thiserror::Error` variant MUST cite a `spec://` URI + fix hint.
- EVERY touched `src/**/*.rs` file MUST be ≤ 600 lines!
- Zero `.unwrap()` / `.expect()` in non-test `src/`.
- Zero `Co-authored-by` / AI attribution in your commit!
- Commit cleanly on branch `vwt/VWT-07a` in `/data/orca/workspaces/vibevm/vibevm-builder-9` (do NOT push!).

### Mandatory Verification Before Reporting `worker_done`
1. `rustfmt --edition 2024 --check` on all touched `.rs` files
2. `bash tools/cargo-test-ran.sh -p vibe-workspace --lib user_project` & `--lib where_ctx`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory_tests`
4. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_stealth_override` (must witness: normal repo + `.bare/` + 2-worktree repo with tracked `AGENTS.md` -> `override init --stealth` leaves `git status` clean, `where_ctx/layers.rs` parses `stealth = true` cleanly, `status`/`disable`/`enable` work with no `vibe.toml`, `materialize-local` hides `CLAUDE.local.md`/`AGENTS.override.md` via `<git-common-dir>/info/exclude` while leaving tracked `AGENTS.md` byte-identical, and `materialize-local --remove` cleans up completely!)
5. `cargo xtask specmap && cargo xtask specmap --check && cargo xtask fs-guard check && cargo xtask conform check` (0 new findings!)
6. Commit cleanly on `vwt/VWT-07a` (no `Co-authored-by`) and report commit SHA, touched files + line counts, and exact test results.
