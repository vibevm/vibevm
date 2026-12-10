# Entry USD-04 — Checkout-Authorized Downstream Consumers (`vibe-facts`, `FactsSyncCheck`, `vibe where`, `vibe coverage`, CLI)

**Wave:** 2c (branch `usd/USD-04`, `vibevm-builder-8`, parallel with `USD-02` & `USD-03`)
**Depends on:** `USD-01` merged on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS`

## Allowed Write Area (Strictly Disjoint From `USD-02` & `USD-03`!)
- `crates/vibe-facts/src/{lib.rs,scan.rs,scan/dialect.rs,scan/dialect_tests.rs,sync.rs,sync/dialect_sync.rs}` *(watch `scan.rs` 570 lines & `scan/dialect.rs` 533 lines — extract new helpers into sibling submodules so every file stays `< 600`!)*
- `crates/vibe-facts/tests/dialect_facts_sync.rs` *(new)*
- `crates/vibe-check/src/{lib.rs,checks/facts_sync.rs}` *(watch `lib.rs` 582 lines — keep net change `<= 4` lines!)*
- `crates/vibe-workspace/src/where_ctx/{sources.rs,position.rs,phrase.rs,report.rs,layers.rs}` + `where_ctx/*_tests.rs`
- `crates/vibe-requirements/src/sources.rs` + unit test module if needed
- `crates/vibe-trace/src/{docscan.rs,providers.rs,providers/coverage.rs,providers/coverage_tests.rs}` *(split helper module if needed to stay `< 600`)*
- `crates/vibe-cli/src/commands/{facts.rs,facts/selected.rs,coverage.rs,where_cmd.rs}` *(watch `facts.rs` 512 lines)*
- `crates/vibe-cli/tests/cli_unified_specdoc_consumers.rs` *(new integration suite)*

**FORBIDDEN:** `crates/vibe-specdoc/**`, `crates/vibe-dialect/**`.
*(Note for unit/integration tests in `USD-04`: until `USD-02`/`USD-03` merge in Wave 3, you can test dialect `FactOrigin` / `Fact` consumer plumbing both with synthetic `LoweredDocument` / `lower_blocks_with_origins` fixtures AND with any dialect body route already calling `lower_blocks` such as SpecKit `body.rs` / OpenSpec `lex.rs`!)*

## Required Deliverables
1. **Checkout-Authorized `vibe-facts` Census, `sync`, `FactsSyncCheck` & `vibe facts` CLI:**
   - In `vibe-facts/src/scan.rs` & `scan/dialect.rs`:
     - Export `observe_authored_source_anchored(root: &Path, bound_target: Option<&Path>, coordinate: &str, kind: FactsKind) -> Result<AuthoredSourceObservation, RegistryError>` (`observe_authored_source` delegates with `None`).
     - Use `capture_dialect_tree_anchored(root, bound_target, row, DialectCaptureLimits::default())` for dialect rows (returning a typed error if a `SourceAnchor::Target` row has `bound_target == None` rather than silently producing an empty tree!).
     - Map `LoweredDocument.fact_origins` (`id -> start_line`) onto emitted `FactRow`s so dialect body facts report their exact physical Markdown start line instead of the enclosing section's start line!
   - In `vibe-facts/src/sync.rs` (+ `sync/dialect_sync.rs` helper to stay `< 600` lines):
     - Export `check_with_target(project_root: &Path, bound_target: Option<&Path>, registry: &Registry)` and `reconcile_with_target(project_root: &Path, bound_target: Option<&Path>, registry: &mut Registry)` (`check` & `reconcile` delegate with `None`).
     - Resolve cited `origin="spec"` host documents belonging to a declared dialect mount directly from authoritative anchored in-memory dialect lowering (reporting physical authored dialect file & line on mismatches — NEVER reading stale physical mirrors, and returning `Err` with ZERO registry deletions whenever a cited `SourceAnchor::Target` source has `bound_target == None` or fails capture!).
   - In `vibe-check`: wire `FactsSyncCheck::run_with_target(project_root, bound_target, report)` inside `check_project_with_target` (`lib.rs`).
   - In `vibe-cli/src/commands/facts.rs`: flatten `TargetPairArgs` (`--vibe-dir`, `--source-dir`), resolve via `stealth_select`, and pass `selected.bound_target.as_deref()` into `vibe-facts` scan/sync operations!
2. **Exact Anchor → Authored File & Line Range in `vibe where` (`where_ctx/**` + `commands/where_cmd.rs`):**
   - Add optional `pub authored_lines: Option<(u32, u32)>` (`#[serde(skip_serializing_if = "Option::is_none")]`) on `WhereSourceContext` (`where_ctx/report.rs`) and display `:<start>-<end>` in human text output when present.
   - When `WhereReport::inspect_anchored` receives a `spec://<group>/<name>/<mount>/<doc>#<ANCHOR>` query (or `#<ANCHOR>` matching a dialect unit/fact), verify mirror/source freshness, resolve `editable_source_path` (`<vibe_root>/...` for `Project`, `<bound_target>/...` for `Target`), and look up `<ANCHOR>` in the authoritative in-memory lowered document's `units` (`UnitOrigin`) and `fact_origins` (`FactOrigin`) to populate `authored_lines = Some((start_line, end_line))`!
3. **Checkout-Authorized `vibe coverage` (`vibe-requirements/src/sources.rs` + `vibe-trace` + `commands/coverage.rs`):**
   - Thread `SelectedWorkspace.bound_target` onto host `SourceCoord` in `vibe-requirements/src/sources.rs` and call `observe_authored_source_anchored` so Overlay Stealth `SourceAnchor::Target` `kind=req` sections enter the expected coverage set.
   - Add `HostTraceCoverage::with_target(workspace_root: PathBuf, bound_target: Option<PathBuf>)` in `vibe-trace` (`commands/coverage.rs` passes `selected.bound_target.clone()`): when `bound_target` is `Some(target)`, scan code `specmark` items/edges in `target` (in addition to `workspace_root` if distinct) AND scan `<workspace_root>/.vibe/mirrors/<checkout_key(target)>/<mount>/*.xml` lowered spec units rebasing their URIs cleanly to `spec://<coord>/<mount>/<doc>#<ANCHOR>`!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + all modified/created `.rs` files `< 600` physical lines (`scan.rs`, `scan/dialect.rs`, `vibe-check/src/lib.rs`, `commands/facts.rs` strictly `< 600`!).
2. Focused new tests:
   - `dialect_facts_census_and_sync_respect_target_anchor_and_never_delete_on_missing_target`
   - `where_resolves_dialect_section_and_fact_uri_to_editable_file_and_lines_across_worktrees`
   - `coverage_resolves_overlay_stealth_target_units_and_code_edges`
3. `TMPDIR=/tmp cargo test --locked -p vibe-facts`
4. `TMPDIR=/tmp cargo test --locked -p vibe-check checks::facts_sync::`
5. `TMPDIR=/tmp cargo test --locked -p vibe-workspace where_ctx::`
6. `TMPDIR=/tmp cargo test --locked -p vibe-trace`
7. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_unified_specdoc_consumers --test cli_facts --test cli_facts_declared --test cli_facts_selected --test cli_coverage --test where_context`
8. `TMPDIR=/tmp cargo check --locked --workspace --all-targets`
9. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
10. Clean commit on `usd/USD-04` (zero AI attribution, NO `git push`).
