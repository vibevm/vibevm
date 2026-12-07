##subagent-quiet-clause

You are the bounded Mode 3 Executor for **`VWT-06`** (`vibe wt` CLI Adapter & Cache-Stable Boot Prefix Hydration) working inside `/data/orca/workspaces/vibevm/vibevm-builder-8` (branch `vwt/VWT-06`, cleanly synced to `main` `b7165e059`).

Follow `##subagent-quiet-clause`: do NOT run the 145k full session boot or read unrelated docs. Read ONLY:
1. `/data/git/vibevm/campaigns/vwt-reflink-vibedeps-2026-12/entries/VWT-06.md`
2. `crates/vibe-wt/src/lib.rs`, `crates/vibe-wt/src/cli.rs`, `crates/vibe-wt/src/ops_switch.rs`, `crates/vibe-wt/src/ops_switch/init.rs`
3. `crates/vibe-reflink/src/lib.rs`, `crates/vibe-workspace/src/vibedeps/cas.rs`, `crates/vibe-workspace/src/vibedeps/hygiene.rs`
4. `crates/vibe-workspace/src/system_prompt.rs` (and `system_prompt/` submodules to see `SYSTEM.md`, `SYSTEM.meta.json`, `AGENT-LANE.md`, `boot/local/*` freshness & digest calculation!)
5. `crates/vibe-cli/Cargo.toml`
6. `crates/vibe-cli/src/cli/mod.rs`, `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`
7. `crates/vibe-cli/src/commands/mod.rs`

### Owned Write Area (strictly inside your worktree!)
- `crates/vibe-workspace/src/system_prompt/hydrate.rs` (new)
- `crates/vibe-workspace/src/system_prompt.rs` (expose `pub mod hydrate;`, currently 322 LOC — keep ≤ 600 LOC)
- `crates/vibe-cli/Cargo.toml` (add `vibe-wt = { workspace = true }` and `vibe-reflink = { workspace = true }`)
- `crates/vibe-cli/src/cli/wt.rs` (new)
- `crates/vibe-cli/src/cli/mod.rs` (wire `Command::Wt(wt::WtArgs)`)
- `crates/vibe-cli/src/cli/mcp_inventory_tests.rs` (classify ONLY live `wt` subcommands — ZERO dead rules!)
- `crates/vibe-cli/src/commands/wt.rs` (new)
- `crates/vibe-cli/src/commands/mod.rs`
- `crates/vibe-cli/tests/cli_wt.rs` (new integration/E2E test suite)

### Exact Functional Requirements
1. **Cache-Stable Boot Prefix Hydration (`crates/vibe-workspace/src/system_prompt/hydrate.rs`):**
   - `hydrate_boot_prefix(src_root: &Path, dst_root: &Path, link_mode: LinkMode, cache: &mut CapabilityCache) -> Result<PrefixHydrationReport, WorkspaceError>`:
     - Inspects `vibevm/vibespecs/boot/{SYSTEM.md, SYSTEM.meta.json, AGENT-LANE.md}` and `vibevm/vibespecs/boot/local/*` in `src_root`.
     - Verifies freshness: checks `SYSTEM.meta.json` (`source_digest` / `inputs_hash` — inspect the real field name in `system_prompt/`) against the target worktree's current boot inputs (e.g. comparing `vibe.toml`, `vibe.lock`, `vibevm/vibespecs/boot/INDEX.md`, `STATIC.xml`/`STATIC.md` between `src_root` and `dst_root`, or computing freshness directly via existing `system_prompt` freshness checker!).
     - When **fresh**: reflinks/copies **byte-identical** `SYSTEM.md`, `SYSTEM.meta.json`, `AGENT-LANE.md`, and `boot/local/*` into `dst_root/vibevm/vibespecs/boot/` (preserving exact bytes so parallel worktrees immediately share LLM prompt-cache hits!), reporting `hydrated_files`, `reflinked_files`, `copied_files`, `needs_rebuild: false`.
     - When **stale or missing**: returns `needs_rebuild: true` without copying stale bytes, so `vibe wt init` knows to rebuild cleanly (or report rebuild needed if offline/no boot config).
2. **`vibe wt` CLI Subcommand (`crates/vibe-cli/src/cli/wt.rs` & `crates/vibe-cli/src/commands/wt.rs`):**
   - Exposes `vibe wt <init|switch|list|remove|prune|merge|df|shell-init|for-each|approvals>`, delegating pure Git worktree operations directly to `vibe-wt`'s library (`vibe_wt::*`).
   - **`vibe wt init` (Orca setup-hook one-liner!):**
     1. Runs `vibe-wt` hydration (`init`: `.worktreeinclude`, `.vwt.toml`, monotonic `VWT_SLOT`, `.env.vwt`).
     2. If target worktree is a VibeVM project (`vibe.toml` present):
        - Resolves 3-tier `LinkMode` (`CLI --link-mode > .vibe/settings.local.toml > vibe.toml > ~/.vibe/config.toml`) via `vibe_core::user_config::linking::resolve_linking_mode` + `vibe_workspace::vibedeps::cas::linking_mode_from_choice`.
        - Hydrates `vibevm/vibedeps/` from same-volume `storage.toml` CAS store (or from source worktree's `vibevm/vibedeps/` when present!) via `vibe_reflink` (offline, zero-copy CoW!) AND ensures `vibedeps` root hygiene dotfiles (`ensure_vibedeps_hygiene`) when not symlinked!
        - Carries over `.vibe/settings.local.toml` from source worktree if absent in target (using `LinkMode::Copy` so each worktree can edit local settings independently).
        - Runs `hydrate_boot_prefix()` for byte-identical `SYSTEM.md`, `SYSTEM.meta.json`, `AGENT-LANE.md`, and `boot/local/*`!
   - **`vibe wt switch -c ...`**: automatically invokes the same VibeVM post-creation hydration unless `--no-init` is passed!
   - **`mcp_inventory_tests.rs`:** Add ONLY live rule(s) matching the subcommands present right now (`rule("wt", LocalFilesystemOrTransportPlumbing)`, plus `rule("wt shell-init", InteractiveTuiOrShell)` if matching a real leaf). Do NOT add a `wt exec` rule yet (`VWT-07` adds `exec`, and dead rules fail `mcp_inventory_tests`!).

### Strict Quality & Discipline Rules
- Cite live baseline anchor `spec://org.vibevm.core/vibevm/common/PROP-076#SYS-HARNESS-DELIVERY` in `specmark::scope!`.
- Every new `thiserror::Error` variant MUST cite a `spec://` URI + fix hint.
- EVERY touched `src/**/*.rs` file MUST be ≤ 600 lines!
- Zero `.unwrap()` / `.expect()` in non-test `src/`.
- Use `CARGO_TARGET_DIR=/data/git/vibevm/target` (or local target if preferred — check disk space) for fast incremental compilation!
- Zero `Co-authored-by` / AI attribution in your commit!
- Commit your finished work cleanly on branch `vwt/VWT-06` in `/data/orca/workspaces/vibevm/vibevm-builder-8` (do NOT push!).

### Mandatory Verification Before Reporting `worker_done`
1. `rustfmt --edition 2024 --check` on all touched `.rs` files
2. `bash tools/cargo-test-ran.sh -p vibe-workspace --lib system_prompt`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory_tests`
4. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt` (must witness: byte-identical `SYSTEM.md` hydration, stale-prefix `needs_rebuild = true` refusal, and `vibe wt init` on an Orca-style externally created worktree hydrating `vibedeps` + `.vibe/settings.local.toml` + `SYSTEM.md`!)
5. `cargo xtask specmap && cargo xtask specmap --check && cargo xtask fs-guard check && cargo xtask conform check` (0 new findings!)
6. Commit cleanly on `vwt/VWT-06` (no `Co-authored-by`) and report commit SHA, touched files + line counts, and exact test results.
