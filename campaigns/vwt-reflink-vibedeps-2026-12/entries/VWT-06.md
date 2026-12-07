# Entry `VWT-06` — `vibe wt` CLI Adapter & Cache-Stable Prefix Hydration (`vibe-cli`, `vibe-workspace`)

- **Milestone:** M3 (`vibe wt` Adapter & Prefix Hydration) · **Wave:** 4 · **Depends on:** `VWT-04`, `VWT-05b`
- **Live `specmark` Anchor (Waves 1–5):** `spec://org.vibevm.core/vibevm/common/PROP-076#SYS-HARNESS-DELIVERY` (upgraded in `VWT-08`)
- **Owned Write Area (Verified Against `HEAD b63012295`):**
  - `crates/vibe-workspace/src/system_prompt/hydrate.rs` (new)
  - `crates/vibe-workspace/src/system_prompt.rs` (expose `pub mod hydrate;`, currently 322 LOC — keep ≤ 600 LOC)
  - `crates/vibe-cli/Cargo.toml` (add `vibe-wt` and `vibe-reflink` dependencies)
  - `crates/vibe-cli/src/cli/wt.rs` (new)
  - `crates/vibe-cli/src/cli/{mod.rs, mcp_inventory_tests.rs}` (wire `Command::Wt` and classify ONLY live subcommands — zero dead rules per Gate F P1-4!)
  - `crates/vibe-cli/src/commands/wt.rs` (new)
  - `crates/vibe-cli/src/commands/mod.rs`

## Exact Scope & API Contract
1. **Cache-Stable Prefix Hydration (`vibe-workspace/src/system_prompt/hydrate.rs`):**
   - `hydrate_boot_prefix(src_root: &Path, dst_root: &Path, link_mode: LinkMode, cache: &mut CapabilityCache) -> Result<PrefixHydrationReport, ...>`:
     - Inspects `vibevm/vibespecs/boot/{SYSTEM.md, SYSTEM.meta.json, AGENT-LANE.md}` and `vibevm/vibespecs/boot/local/*` in `src_root`.
     - Verifies freshness by comparing `SYSTEM.meta.json`'s `source_digest` against the target worktree's current boot inputs (if `dst_root` has matching `vibe.toml`/`vibe.lock`/boot files).
     - When **fresh**: reflinks/copies **byte-identical** prefix files (`SYSTEM.md`, `SYSTEM.meta.json`, `AGENT-LANE.md`, `boot/local/*`) into `dst_root/vibevm/vibespecs/boot/` so parallel worktrees immediately share LLM prompt-cache hits!
     - When **stale or missing**: returns `needs_rebuild = true` so `vibe wt init` triggers a clean local boot prefix build rather than copying stale bytes!
2. **`vibe wt` CLI Subcommand (`crates/vibe-cli/src/cli/wt.rs` & `commands/wt.rs`):**
   - Exposes `vibe wt <init|switch|list|remove|prune|merge|df|shell-init|for-each|approvals>`, delegating pure Git worktree operations directly to `vibe-wt`'s library.
   - **`vibe wt init` (Orca setup-hook one-liner!):**
     1. Runs `vibe-wt` hydration (`.worktreeinclude`, `.vwt.toml`, monotonic `VWT_SLOT`, `.env.vwt`).
     2. If target worktree is a VibeVM project (`vibe.toml` + `vibe.lock`):
        - Resolves 3-tier `LinkMode` (`CLI > .vibe/settings.local.toml > vibe.toml > ~/.vibe/config.toml`).
        - Hydrates `vibevm/vibedeps/` from same-volume `storage.toml` CAS store (or source worktree) via `vibe-reflink` (offline, zero-copy CoW!) + writes `vibedeps` root hygiene dotfiles.
        - Carries over `.vibe/settings.local.toml` from source worktree if absent in target (using `LinkMode::Copy` so each worktree can edit local settings independently).
        - Runs `hydrate_boot_prefix()` for byte-identical `SYSTEM.md` / `SYSTEM.meta.json` / `AGENT-LANE.md` / `boot/local/*`!
   - **`vibe wt switch -c ...`** automatically invokes the same VibeVM post-creation hydration unless `--no-init` is passed.
   - **`mcp_inventory_tests.rs` (Gate F P1-4):** Add ONLY `rule("wt", LocalFilesystemOrTransportPlumbing)` (and `rule("wt shell-init", InteractiveTuiOrShell)` if desired) — do NOT add any `wt exec` rule until `VWT-07` adds the `exec` subcommand!
3. **Discipline:** Keep every file ≤ 600 LOC, zero `.unwrap()`/`.expect()` in non-test `src/`.

## Verification (Fail-Before / Pass-After)
- `rustfmt --edition 2024 --check` on all touched files
- `bash tools/cargo-test-ran.sh -p vibe-workspace -p vibe-cli` (including `mcp_inventory_tests`, byte-identical `SYSTEM.md` hydration witness, stale-prefix detection witness, and `vibe wt init` on an Orca-style externally created worktree hydrating `vibedeps` + `.vibe/settings.local.toml` + `SYSTEM.md`!)
- `cargo xtask specmap && cargo xtask specmap --check && cargo xtask fs-guard check && cargo xtask conform check` (0 new findings)
