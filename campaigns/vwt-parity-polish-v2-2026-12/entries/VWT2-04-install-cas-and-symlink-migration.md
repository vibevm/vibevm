##subagent-quiet-clause

# Entry VWT2-04 — Per-Disk CAS + `--link-mode` in `vibe install`/`reinstall` (A1) & `is_symlink_or_junction` Migration (A5)

**Wave:** W3 (depends on W2 `VWT2-01`)  
**Branch:** `vwt2/VWT2-04`  
**Owned Write Surface (strict):**
- `crates/vibe-workspace/**`
- `crates/vibe-orchestrator/src/install/**`
- `crates/vibe-cli/src/cli/pkg.rs`
- `crates/vibe-cli/src/commands/{install,reinstall,clean,cache,uninstall,app,vvm,workspace_tui,refactor,mcp}` (both subdirectories AND top-level `.rs` files such as `clean.rs`, `reinstall.rs`, `uninstall.rs`, etc.)
- Related tests under `crates/vibe-workspace/tests/**`, `crates/vibe-orchestrator/tests/**`, `crates/vibe-cli/tests/**` (do NOT touch `crates/vibe-cli/src/commands/wt*` or `crates/vibe-wt/**`!).

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 A1/A5)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-1-storage-display.md` (§A1, §A5 exact call-site table!)
3. `crates/vibe-reflink/src/lib.rs` (new `is_symlink_or_junction` & `link_tree_with`)
4. `crates/vibe-workspace/src/{install.rs,install/**,vibedeps/cas.rs,vibedeps/derived/materialise.rs}`
5. `crates/vibe-orchestrator/src/install/{mod.rs,args.rs,ready.rs}`
6. `crates/vibe-cli/src/cli/pkg.rs`, `crates/vibe-cli/src/commands/{install/direct.rs,reinstall.rs,reinstall/force.rs,reinstall/regenerate.rs}`

## Deliverables
1. **A1 — Per-Disk CAS & `--link-mode` in `vibe install` / `vibe reinstall`:**
   - Add optional non-global `--link-mode <auto|reflink|hardlink|copy|symlink>` (`Option<LinkModeArg>`, no clap default) to `InstallArgs` and `ReinstallArgs` in `crates/vibe-cli/src/cli/pkg.rs`.
   - Do NOT add unknown fields to `storage.toml` (`1.0.15` backwards compat!). Resolve effective placement via `CLI --link-mode > .vibe/settings.local.toml > project manifest > user linking config > package hardlink preference > auto`.
   - Pass resolved placement policy through `vibe-orchestrator` into `vibe-workspace::install::materialise_resolution_with_prepared` and forced `reinstall`. Preserve legacy public entrypoints with default policy.
   - Plain (non-force) `vibe reinstall --link-mode ...` emits a clear usage diagnostic directing to `--force` (never silently fetches).
   - Inside `vibe-workspace`: branch into verified CAS (`ensure_cas_entry` / `materialize_slot_from_cas`) **after** admission/integrity for eligible versioned immutable slots (never in-place, never `.git`, never overwriting existing slots without workspace rollback/reconciliation; populate CAS outside store lock using real workspace overlay/format context; validate full slot record on CAS reuse).
   - Keep `vibe-install` strictly free of new raw `std::fs` mutations (`fs-guard` zero violations!).
2. **A5 — Semantic `is_symlink_or_junction` Migration:**
   - Replace every listed production `.is_symlink()` / Windows `FILE_ATTRIBUTE_REPARSE_POINT` check in `crates/vibe-workspace/src/**` and non-`wt` `crates/vibe-cli/src/commands/**` (using Scout 1's exact table!) with `vibe_reflink::is_symlink_or_junction(&meta)`.
   - Preserve handle-bound checks in `safe_file.rs` and `slot_cow.rs`, and ensure link classification runs BEFORE `is_dir()` in `rollback.rs`, `checked_placement.rs`, and `slot_diff/plan.rs`.

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`.
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-workspace -p vibe-orchestrator`, targeted `vibe-cli` install/reinstall/clean/mcp_inventory tests, `cargo xtask fs-guard`, `cargo xtask conform`. (Skip `specmap`.)
- Commit cleanly on `vwt2/VWT2-04` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
