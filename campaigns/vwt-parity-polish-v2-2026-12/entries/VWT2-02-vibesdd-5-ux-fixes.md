##subagent-quiet-clause

# Entry VWT2-02 — All 5 VibeSDD UX Fixes (A6)

**Wave:** W1 (independent)  
**Branch:** `vwt2/VWT2-02`  
**Owned Write Surface (strict):**
- `crates/vibe-workflow/**`
- `crates/vibe-requirements/**`
- `xtask/src/specmap.rs` (and `xtask/src/main.rs` CLI arg if needed)
- `crates/vibe-cli/src/cli.rs` (global options doc comments ONLY)
- `crates/vibe-cli/src/cli/workflow.rs`, `crates/vibe-cli/src/cli/change/**`
- `crates/vibe-cli/src/commands/workflow/**`, `crates/vibe-cli/src/commands/units.rs`, `crates/vibe-cli/src/commands/change/**`, `crates/vibe-cli/src/commands/process*`
- `crates/vibe-cli/src/cli/mcp_inventory_tests.rs` (ONLY for `workflow list` and `change op add-doc|drop` verification!)
- Related tests under `crates/vibe-workflow/tests/**`, `crates/vibe-requirements/tests/**`, `crates/vibe-cli/tests/**`

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 A6)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-3-scale-forges-vibesdd.md` (§A6 — exact file:line citations!)
3. `/home/olegchir/temp/VIBESDD.md`
4. The exact files listed in Owned Write Surface above.

## Deliverables (All 5 VibeSDD UX Fixes)
1. **Compact `vibe workflow diagnose` + `vibe workflow list`:**
   - Default human `vibe workflow diagnose` emits a crisp ≤5 KiB summary (domain, coverage, active changes, counts or `not_scanned`, top blockers, next command; omit verbose `import_preview`).
   - Add `--include-import-preview` to restore full human detail.
   - Preserve legacy full `--json` and MCP `workflow_diagnose` payloads by default for `1.0.15` compatibility; add explicit `--compact` flag (usable with `--json`).
   - Add read-only `vibe workflow list [--path ...] [--destination ...]` listing validated sessions deterministically (id, track, generation, storage, status) without mutating/creating storage; classify `workflow list` explicitly in `mcp_inventory_tests.rs`.
2. **`vibe units` partial-read & human diagnostics:**
   - Retain successfully parsed documents/units when another document in the project fails parsing; emit per-file parser diagnostics (`file:line: code: reason; fix: ...`) on stderr in human mode and populate `diagnostics` in `--json`.
   - Preserve fail-closed authority checks for facts, pinning, and folding (partial browsing MUST NOT turn an invalid source into an available authority).
3. **`vibe change op add-doc` / `drop`, `change check` preflight, placeholder stub detection:**
   - Add `vibe change op add-doc` (staged native document-creation delta op, zero baseline writes until `apply`, virtual doc visible to check/review/plan-only/fold) and `vibe change op drop <op-id>` (removes pending op + unreferenced owned payload under writer lock, checks dependent ops).
   - Validate `--parent` at author time (and against projected post-add-doc state) and run writable `fold-would-reformat` preflight inside `vibe change check` reporting exact first differing line + context (never auto-normalizing baseline).
   - Detect untouched generated placeholder scaffolds in `non-empty-artifact` (`unsatisfied: untouched <file> scaffold`) via a shared canonical classifier (never matching arbitrary `TODO` in real user prose).
4. **`cargo xtask specmap --check --with-change <ID>`:**
   - Add explicit `--with-change <ID>` flag to `cargo xtask specmap --check`.
   - Validates open native change, runs read-only dry-run fold, derives virtual post-fold own-unit URIs, reports each matched anchor as `pending-fold` (with code `file:line` + change/op), rejects typos/removed anchors/stale pins/closed changes, and NEVER writes `package.specmap.json` or weakens strict default `specmap --check`.
5. **Concise global `-h`, `[open]`/`[closed]` in `change list`, honest `already closed` in `process status`:**
   - Shorten first-line doc comments on global options in `crates/vibe-cli/src/cli.rs` to ≤80 chars (keeping detailed text in `long_help`).
   - Render `[open]` / `[closed]` / `[unknown]` in `vibe change list` human view without breaking legacy JSON order/fields.
   - In `vibe process status`, distinguish verified `closure.toml` from missing change and report `already closed (closure.toml present)` (keeping non-success exit code).

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; preserve `1.0.15` JSON/MCP compatibility.
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-workflow -p vibe-requirements`, `cargo test -p vibe-cli --lib mcp_inventory` (assert nonzero executed cases!), targeted `vibe-cli` workflow/units/change/process tests, `cargo test -p xtask`, `cargo xtask fs-guard`, `cargo xtask conform` (zero NEW findings vs baseline). (Skip `specmap` in builder worktree; do NOT edit `specmap.json` or `vibedeps/`.)
- Commit cleanly on `vwt2/VWT2-02` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
