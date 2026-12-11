##subagent-quiet-clause

# Worker Brief — Wave 2c (`USD-04`): Checkout-Authorized Downstream Consumers (`vibe-facts`, `FactsSyncCheck`, `vibe where`, `vibe coverage`, CLI)

**Role:** Mode 3 Implementer for `USD-04` (`unified-specdoc-dialects-2026-12`, parallel with `USD-02` & `USD-03`)
**Pinned Base Revision:** `d4227e936` (already checked out on branch `usd/USD-04` in `vibevm-builder-8`)
**Target Branch:** `usd/USD-04` (commit locally on `usd/USD-04`; do NOT `git push`)
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS`

## Mandatory Reading (Read ONLY These Docs + Relevant Consumer Crates)
1. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/entries/USD-04.md`

Do NOT read `vibevm/vibespecs/boot/**` (the 145k boot lane).

## Standing Rules
- **Zero AI attribution:** No `Co-authored-by` or AI credit anywhere. Use Conventional Commits (e.g. `feat(consumers): wire target-anchored dialect facts sync, where line origins and coverage`).
- **No `git push`:** Commit cleanly on `usd/USD-04` only.
- **Strict `< 600` physical lines** on EVERY modified/created `.rs` file (`wc -l <file>` `< 600`). Especially guard tight files: `vibe-facts/src/scan.rs` (570), `vibe-facts/src/scan/dialect.rs` (533), `vibe-check/src/lib.rs` (582 — keep net change `<= 4` lines!), `vibe-cli/src/commands/facts.rs` (512) — extract helper submodules cleanly!
- **Zero `unsafe`**, **zero `.unwrap()`/`.expect()` in non-test production code**, keep `cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `cargo xtask conform check` (`0 new`).
- **Environment:** Use `TMPDIR=/tmp` and your worktree's own default `target/` directory (do NOT set `CARGO_TARGET_DIR` to `/data/git/vibevm/target`, because `USD-02` and `USD-03` are building in parallel!).

## Exact Exported APIs Available From `USD-01` (`d4227e936`)
```rust
// vibe_dialect
pub struct DialectFactOrigin {
    pub id: String,
    pub start_line: u32,
    pub end_line: u32,
}
// On vibe_dialect::LoweredDocument:
pub fact_origins: Vec<DialectFactOrigin>;
// Note: disambiguate `vibe_dialect::DialectFactOrigin` from `vibe_facts::FactOrigin`!
```

## Authorized Write Area (STRICTLY DISJOINT FROM `USD-02` & `USD-03`)
- `crates/vibe-facts/src/**` + `crates/vibe-facts/tests/**`
- `crates/vibe-check/src/{lib.rs,checks/facts_sync.rs}`
- `crates/vibe-workspace/src/where_ctx.rs` + `crates/vibe-workspace/src/where_ctx/**` *(including `provider.rs`, `report.rs`, `position.rs`, `phrase.rs`, `sources.rs`, `layers.rs`, and `*_tests.rs`!)*
- `crates/vibe-requirements/src/sources.rs` + optional `crates/vibe-requirements/src/sources_target_tests.rs`
- `crates/vibe-trace/src/**`
- `crates/vibe-cli/src/commands/{facts.rs,facts/**,coverage.rs,where_cmd.rs}`
- `crates/vibe-cli/tests/cli_unified_specdoc_consumers.rs` *(new Wave 2 integration suite)*

**FORBIDDEN:** `crates/vibe-specdoc/**`, `crates/vibe-dialect/**`, `crates/vibe-cli/tests/cli_spec_annotate_skill.rs`.

## Critical Implementation Checkpoints
1. **Checkout-Authorized `vibe-facts` Census, Fail-Closed `sync`, `FactsSyncCheck` & `vibe facts` CLI (`CONTRACT.md` §4.1):**
   - Preserve `AuthoredFact` and `observe_authored_source(source_root, package_coordinate, source_kind)` 100% struct- and signature-compatible!
   - Add `observe_authored_source_anchored(source_root, bound_target, package_coordinate, source_kind)` using an anchored multi-row capture helper that passes **ALL `node_rows(manifest)`** (preserving sibling mount exclusions!) and held-root witness rechecks on both captures!
   - Add additive `LocatedDialectFact` helper mapping `LoweredDocument.fact_origins`.
   - Implement fail-closed `sync::check_with_target` & `sync::reconcile_with_target` (`check` & `reconcile` delegate with `None`): partition cited `origin="spec"` paths by declared dialect mount *before* `declared::load`; verify the cited dialect row's declared directory exists on the admitted root (`project_root` vs `bound_target`); capture & recheck all witnesses before any registry write; fail closed (`Err`) with **ZERO registry mutations** if `bound_target` is missing, declared directory is absent, or capture/recheck fails!
   - Wire `FactsSyncCheck::run_with_target` in `vibe_check::check_project_with_target` (`<= 4` lines in `vibe-check/src/lib.rs`).
   - Flatten `TargetPairArgs` onto `FactsArgs` in `vibe-cli/src/commands/facts.rs` and resolve via `stealth_select::selected`.
2. **Per-Hit `WhereHit.authored_lines` in `vibe where` (`CONTRACT.md` §4.2):**
   - Add `#[serde(skip_serializing_if = "Option::is_none")] pub authored_lines: Option<(u32, u32)>` on `WhereHit` (`where_ctx/report.rs`), updating ALL `WhereHit` literals including `where_ctx/provider.rs`!
   - Route exact `spec://<group>/<name>/<mount>/<doc>#<ANCHOR>` URIs and `#<ANCHOR>` shorthands in `WhereReport::inspect_anchored`: verify **both** source and output mirror hashes, resolve `editable_source_path` (`project_root` vs `bound_target`), populate `WhereHit.authored_lines` from `LoweredDocument.units` or `LoweredDocument.fact_origins`, and render `:<start>-<end>` in `commands/where_cmd.rs`!
3. **Unit-Struct-Compatible `HostTraceCoverage` & Conservative Provenance (`CONTRACT.md` §4.3):**
   - Keep `pub struct HostTraceCoverage;` as a **unit struct** (`&HostTraceCoverage` in `vibe-mcp`, `vibe-workflow`, `change/review.rs` untouched!).
   - Add `HostTraceCoverage::with_target(selected_root: PathBuf, bound_target: Option<PathBuf>) -> TargetedHostTraceCoverage` implementing `TraceCoverageProvider` (wired in `commands/coverage.rs`) + thread `bound_target` onto host `SourceCoord` in `vibe-requirements/src/sources.rs`.
   - Remember Wave 2 test split (`USD-04.md`): test `fact_origins` body-line resolution via in-process unit tests supplying `LoweredDocument` with populated `fact_origins` (since `USD-02`/`USD-03` populate `fact_origins` in parallel branches), and test real CLI target capture, fail-closed sync, section-URI `where` line ranges, and Overlay Stealth `coverage` via `cli_unified_specdoc_consumers.rs`!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + `wc -l < 600` on every modified/created `.rs` file.
2. All 5 focused Wave 2 witnesses in `USD-04.md` pass.
3. `TMPDIR=/tmp cargo test --locked -p vibe-facts`
4. `TMPDIR=/tmp cargo test --locked -p vibe-check checks::facts_sync::`
5. `TMPDIR=/tmp cargo test --locked -p vibe-workspace where_ctx::`
6. `TMPDIR=/tmp cargo test --locked -p vibe-trace`
7. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_unified_specdoc_consumers --test cli_facts --test cli_facts_declared --test cli_facts_selected --test cli_coverage --test where_context`
8. `TMPDIR=/tmp cargo check --locked --workspace --all-targets`
9. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
10. Clean commit on `usd/USD-04` (no `git push`).

Report commit SHA, branch, physical line counts of all modified/created `.rs` files, and exact test counts.
