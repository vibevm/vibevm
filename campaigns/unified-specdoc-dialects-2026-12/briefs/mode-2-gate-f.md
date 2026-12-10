##subagent-quiet-clause

# Mode 2 Gate F Cold Entry Review Brief — `unified-specdoc-dialects-2026-12`

**Role:** Mode 2 Gate F Cold Reviewer (`unified-specdoc-dialects-2026-12`)
**Output Report Path (ONLY file you may write):** `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/audit/raw/gate-f-review.md`

## Rules
- **Do NOT read** `vibevm/vibespecs/boot/**` (the 145k boot lane).
- **Read-only review:** Do NOT edit any product file, do NOT run `cargo build` or `cargo test`, and do NOT create any git commit.
- Read the 8 Mode 2 documents under `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/`:
  - `VISION.md`, `TRIAGE.md`, `CONTRACT.md`, `PLAN.md`, `entries/USD-01.md`, `entries/USD-02.md`, `entries/USD-03.md`, `entries/USD-04.md`
  - Plus the 3 spec anchors in `vibevm/vibespecs/common/{PROP-081*,PROP-082*,PROP-083*}` and `vibevm/vibespecs/changes/chg-13ad0ce0c218103374dd575fdb939a00/{intent.md,acceptance.md}`.
- Then verify every type, function signature, struct literal, exhaustive match, write-area boundary, and physical line count directly against the Rust codebase (`crates/**`, `xtask/**`).

## Mandatory Gate F Checklist (Report `PASS` or `REVISE` With Numbered Actionable Blockers)
1. **Cross-Wave Compilation & Struct-Literal Completeness:**
   - Check EVERY struct/enum modified in `USD-01` (`LoweredDocument`, `LoweredBlocks`, etc.) and `USD-04` (`WhereSourceContext`, `FactsArgs`, `SourceCoord`, `HostTraceCoverage`): are there ANY struct literals, pattern destructurings, or exhaustive matches outside the owning entry's write area that would break `cargo check --locked --workspace --all-targets`?
2. **Parallel Wave 2 Strict Disjointness (`USD-02` vs `USD-03` vs `USD-04`):**
   - Verify zero file overlap across `USD-02`, `USD-03`, and `USD-04`, AND check whether `USD-04`'s consumer code needs `LoweredDocument.fact_origins` to already be populated by `openspec`/`speckit` during Wave 2 tests (flag any test in `USD-04` that assumes `USD-02`/`USD-03` are already merged!).
3. **Contract vs Real Rust Signatures:**
   - Verify exact existing types/imports in `vibe-specdoc` (`UnitKind`, `StatusEl`, `Relation`, `Block`, `md_attrs`), `vibe-dialect` (`Diagnostic`, `INVALID_KEY`, `DUPLICATE_KEY`, `UNSUPPORTED_CONSTRUCT`, `UnitOrigin`), `vibe-facts` (`observe_authored_source`, `FactRow`, `sync::check`, `sync::reconcile`), `vibe-check` (`FactsSyncCheck`, `check_project_with_target`), `vibe-workspace::where_ctx` (`WhereReport::inspect_anchored`, `WhereSourceContext`), `vibe-requirements` (`sources.rs`), `vibe-trace` (`HostTraceCoverage`, `observed_host_map`), and `vibe-cli` (`commands/facts.rs`, `commands/coverage.rs`, `commands/where_cmd.rs`, `TargetPairArgs`).
4. **600-Line Ceiling & Safety / Hygiene Risks:**
   - Check `wc -l` on every tight file in `USD-01..USD-04` (`md_in.rs`, `doc.rs`, `openspec/change/delta.rs`, `speckit/spec/scan.rs`, `vibe-facts/src/scan.rs`, `vibe-facts/src/scan/dialect.rs`, `vibe-check/src/lib.rs`, `commands/facts.rs`) and flag any file needing an explicit helper-module split in its allowed write area.
   - Check for any `fs-guard` or `conform` hazards (e.g. raw `std::fs` in SafeFS-guarded crates).

Write the complete Gate F report to `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/audit/raw/gate-f-review.md` and report completion.
