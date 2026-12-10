# Entry USD-04 — Checkout-Authorized Downstream Consumers (`vibe-facts`, `FactsSyncCheck`, `vibe where`, `vibe coverage`, CLI)

**Wave:** 2c (branch `usd/USD-04`, `vibevm-builder-8`, parallel with `USD-02` & `USD-03`)
**Depends on:** `USD-01` merged on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS`

## Allowed Write Area (Strictly Disjoint From `USD-02` & `USD-03`!)
- `crates/vibe-facts/src/**` + `crates/vibe-facts/tests/**` *(explicitly authorize helper submodules such as `src/scan/dialect_located.rs` and `src/sync/dialect_sync.rs` so `scan.rs` 570 lines and `scan/dialect.rs` 533 lines stay strictly `< 600`!)*
- `crates/vibe-check/src/{lib.rs,checks/facts_sync.rs}` *(keep `lib.rs` 582 lines net change `<= 4` lines; put logic/tests in `checks/facts_sync.rs`!)*
- `crates/vibe-workspace/src/where_ctx.rs` + `crates/vibe-workspace/src/where_ctx/**` *(explicitly including `provider.rs`, `report.rs`, `position.rs`, `phrase.rs`, `sources.rs`, `layers.rs`, and `*_tests.rs`!)*
- `crates/vibe-requirements/src/sources.rs` + optional `sources_target_tests.rs`
- `crates/vibe-trace/src/**` *(explicitly including `providers.rs`, `providers/coverage.rs`, `providers/provenance.rs`, `docscan.rs`, `docscan/observed.rs`, and new `providers/targeted_coverage.rs` + tests!)*
- `crates/vibe-cli/src/commands/{facts.rs,facts/**,coverage.rs,where_cmd.rs}` *(extract host-target helper under `commands/facts/` if `facts.rs` 512 lines nears 600)*
- `crates/vibe-cli/tests/cli_unified_specdoc_consumers.rs` *(new Wave 2 integration suite)*

**FORBIDDEN:** `crates/vibe-specdoc/**`, `crates/vibe-dialect/**`.

## Required Deliverables
1. **Checkout-Authorized `vibe-facts` Census, Fail-Closed `sync`, `FactsSyncCheck` & `vibe facts` CLI (`CONTRACT.md` §4.1):**
   - Preserve `AuthoredFact` and `observe_authored_source(source_root: &Path, package_coordinate: &str, source_kind: SourceKind) -> Result<AuthoredSourceObservation, RegistryError>` 100% struct- and signature-compatible!
   - Add `observe_authored_source_anchored(source_root: &Path, bound_target: Option<&Path>, package_coordinate: &str, source_kind: SourceKind) -> Result<AuthoredSourceObservation, RegistryError>` using an anchored multi-row capture helper that passes **ALL `node_rows(manifest)`** (preserving sibling mount exclusions!) and held-root witness rechecks on both captures!
   - Add additive `LocatedDialectFact` helper in `vibe-facts` mapping `LoweredDocument.fact_origins` (`vibe_dialect::DialectFactOrigin` — disambiguate from `vibe_facts::FactOrigin`!).
   - Implement fail-closed `sync::check_with_target` & `sync::reconcile_with_target` (`check` & `reconcile` delegate with `None`, returning `Result<Vec<SyncMismatch>, RegistryError>`):
     - Partition cited `origin="spec"` paths into declared dialect mounts vs native paths *before* `declared::load` (uncited dialect rows do not block normal native sync).
     - For any cited dialect row: verify the declared source directory exists on the admitted root (`project_root` vs `bound_target`), capture & recheck all native + dialect witnesses before any registry write, and lower in memory. If `bound_target` is `None` for a `Target` row, or the declared directory is absent, or capture/recheck fails, fail closed (`Err`) with **ZERO registry mutations** (test that a mixed native+dialect registry stays byte-identical on error!).
   - Wire `FactsSyncCheck::run_with_target` inside `vibe_check::check_project_with_target` (`<= 4` lines in `vibe-check/src/lib.rs`).
   - Flatten `TargetPairArgs` onto `FactsArgs` in `vibe-cli/src/commands/facts.rs` and resolve via `stealth_select::selected` for host scan/sync commands.
2. **Per-Hit `WhereHit.authored_lines` in `vibe where` (`CONTRACT.md` §4.2):**
   - Add `#[serde(skip_serializing_if = "Option::is_none")] pub authored_lines: Option<(u32, u32)>` on **`WhereHit`** (`where_ctx/report.rs`), updating ALL `WhereHit` literals including `where_ctx/provider.rs:50`!
   - Route exact `spec://<group>/<name>/<mount>/<doc>#<ANCHOR>` URIs and `#<ANCHOR>` shorthands in `WhereReport::inspect_anchored`: verify **both** source and output mirror hashes (`where_ctx/sources.rs`), resolve `editable_source_path` (`project_root` vs `bound_target`), populate `WhereHit.authored_lines` from `LoweredDocument.units` (`UnitOrigin`) or `LoweredDocument.fact_origins` (`DialectFactOrigin`), and render `:<start>-<end>` in `commands/where_cmd.rs`!
3. **Unit-Struct-Compatible `HostTraceCoverage` & Conservative Provenance (`CONTRACT.md` §4.3):**
   - Keep `pub struct HostTraceCoverage;` as a **unit struct** (`&HostTraceCoverage` in `vibe-mcp`, `vibe-workflow`, `change/review.rs` untouched!).
   - Add `HostTraceCoverage::with_target(selected_root: PathBuf, bound_target: Option<PathBuf>) -> TargetedHostTraceCoverage` implementing `TraceCoverageProvider` (wired in `commands/coverage.rs`), plus thread `bound_target` onto host `SourceCoord` in `vibe-requirements/src/sources.rs`:
     - Scans target checkout code `specmark` edges + `<selected_root>/.vibe/mirrors/<checkout_key(target)>/<mount>/**/*.xml` (verifying `LOWERED.toml` freshness and rebasing URIs to `spec://<coord>/<mount>/<doc>#<ANCHOR>`), setting combined `MapObservation.state = MapState::Unknown` (`head = None`) when `target` is a disjoint external checkout.

## Mandatory Verification Gates (Wave 2 Split Per Gate F Blocker 6)
*(Note: Because `USD-02`/`USD-03` populate `LoweredDocument.fact_origins` in parallel branches, prove `fact_origins` body-line plumbing via in-process consumer unit tests in Wave 2, while proving real CLI target capture, fail-closed sync, section-URI `where` ranges, and Overlay Stealth `coverage` via subprocess CLI tests! Wave 3 runs the combined real-CLI fact-line suite after merging `USD-02`+`USD-03`+`USD-04`.)*
1. `rustfmt --edition 2024 --check` + all modified/created `.rs` files `< 600` physical lines.
2. Focused Wave 2 tests:
   - In-process `fact_origins` witnesses: `located_dialect_facts_use_body_fact_origin_not_section_header`, `where_hit_populates_fact_origin_authored_lines_per_hit`
   - Real CLI / library topology witnesses: `dialect_facts_sync_fails_closed_on_missing_target_or_absent_mount_preserving_mixed_registry_bytes`, `where_resolves_dialect_section_uri_to_editable_file_and_lines_across_worktrees`, `coverage_resolves_overlay_stealth_target_units_and_code_edges_with_conservative_provenance`
3. `TMPDIR=/tmp cargo test --locked -p vibe-facts`
4. `TMPDIR=/tmp cargo test --locked -p vibe-check checks::facts_sync::`
5. `TMPDIR=/tmp cargo test --locked -p vibe-workspace where_ctx::`
6. `TMPDIR=/tmp cargo test --locked -p vibe-trace`
7. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_unified_specdoc_consumers --test cli_facts --test cli_facts_declared --test cli_facts_selected --test cli_coverage --test where_context`
8. `TMPDIR=/tmp cargo check --locked --workspace --all-targets`
9. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
10. Clean commit on `usd/USD-04` (zero AI attribution, NO `git push`).
