##subagent-quiet-clause

# Worker Brief — Wave 2b (`USD-03`): SpecKit 1.4 Unified Vibe SpecDoc Lowering, Heading Attributes, Owner Metadata & FR Code-Fence Continuations

**Role:** Mode 3 Implementer for `USD-03` (`unified-specdoc-dialects-2026-12`, parallel with `USD-02` & `USD-04`)
**Pinned Base Revision:** `d4227e936` (already checked out on branch `usd/USD-03` in `vibevm-builder-7`)
**Target Branch:** `usd/USD-03` (commit locally on `usd/USD-03`; do NOT `git push`)
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-083#SPECKIT-VIBESPECDOC-ENRICHMENT`

## Mandatory Reading (Read ONLY These Docs + Relevant `vibe-dialect` / `vibe-specdoc` Code)
1. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/entries/USD-03.md`

Do NOT read `vibevm/vibespecs/boot/**` (the 145k boot lane).

## Standing Rules
- **Zero AI attribution:** No `Co-authored-by` or AI credit anywhere. Use Conventional Commits (e.g. `feat(dialect): enrich speckit 1.4 with Vibe SpecDoc carriers, heading attrs and FR code fences`).
- **No `git push`:** Commit cleanly on `usd/USD-03` only.
- **Strict `< 600` physical lines** on EVERY modified/created `.rs` file (`wc -l <file>` `< 600`). Watch `crates/vibe-dialect/src/speckit/spec/scan.rs` (494 lines) — extract helper submodules under `crates/vibe-dialect/src/speckit/` if needed!
- **Zero `unsafe`**, **zero `.unwrap()`/`.expect()` in non-test production code**, keep `cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `cargo xtask conform check` (`0 new`).
- **Environment:** Use `TMPDIR=/tmp` and your worktree's own default `target/` directory (do NOT set `CARGO_TARGET_DIR` to `/data/git/vibevm/target`, because `USD-02` and `USD-04` are building in parallel!).

## Exact Exported APIs Available From `USD-01` (`d4227e936`)
```rust
// vibe_specdoc::dialect_fragment
pub enum OwnerMetaLine {
    NotMetadata,
    Status(StatusEl),
    Relation(Relation),
    Invalid(String),
}
pub enum HeadingBraceOutcome {
    Plain,
    Parsed {
        clean_title: String,
        id: String,
        kind: Option<UnitKind>,
        key: Option<String>,
        labels: Vec<String>, // assign to section.label (singular!)
    },
    Invalid(String),
}
pub fn parse_owner_meta_line(trimmed: &str) -> OwnerMetaLine;
pub fn parse_heading_brace_attrs(heading_title: &str) -> HeadingBraceOutcome;

// vibe_dialect::{DialectFactOrigin, blocks::{LoweredBlocks, lower_blocks_with_origins}, vibe_ledger::{mark_authored_section, validate_document_namespace}}
pub struct DialectFactOrigin { pub id: String, pub start_line: u32, pub end_line: u32 }
pub struct LoweredBlocks {
    pub blocks: Vec<BlockNode>,
    pub fact_origins: Vec<crate::DialectFactOrigin>,
    pub diagnostics: Vec<Diagnostic>,
}
pub fn lower_blocks_with_origins(markdown: &str, file: &str, first_line: u32) -> LoweredBlocks;
pub fn mark_authored_section(origin: &mut UnitOrigin);
pub fn validate_document_namespace(
    doc: &mut SpecDoc,
    file: &str,
    title_line: Option<u32>,
    structural_ids: &BTreeSet<String>,
    units: &mut Vec<UnitOrigin>,
    fact_origins: &mut Vec<DialectFactOrigin>,
    diagnostics: &mut Vec<Diagnostic>,
);
```

## Authorized Write Area (STRICTLY DISJOINT FROM `USD-02` & `USD-04`)
- `crates/vibe-dialect/src/speckit/**`
- `crates/vibe-dialect/tests/speckit_*.rs` (including new `crates/vibe-dialect/tests/speckit_vibe_specdoc.rs`)

**FORBIDDEN:** `crates/vibe-specdoc/**`, `crates/vibe-dialect/src/{blocks,recipe,vibe_ledger,lib,manifest,patch}.rs`, `crates/vibe-dialect/src/openspec/**`, `crates/vibe-dialect/tests/openspec_*`, `crates/vibe-facts/**`, `crates/vibe-check/**`, `crates/vibe-workspace/**`, `crates/vibe-requirements/**`, `crates/vibe-trace/**`, `crates/vibe-cli/**`.

## Critical Implementation Checkpoints
1. **Rich Body Lowering & Physical `fact_origins`:**
   - Switch both `lower_blocks` call sites in `speckit/body.rs` (section body slices and stripped `FR-NNN` / `SC-NNN` / scenario item text) to `lower_blocks_with_origins`, preserving exact 1-based physical file line numbers across blanked lines, omitted metadata lines, and stripped prefixes/indentations, and populate `LoweredDocument.fact_origins`!
   - Keep `questions.rs` containing-unit lookup strictly section-only (`LoweredDocument.units`) and `tasks.rs` work-item extraction (`- [ ] T001 ...`) 100% unchanged.
2. **Heading `{#id kind=... key="..." label="..."}` Brace Attributes (`mark_authored_section`):**
   - On non-structural headings (non-special H2/H3 in `spec.md` & `constitution.md`, and H2–H6 in plain docs `plan.md`, `tasks.md`, `research.md`, `data-model.md`, `quickstart.md`, `contracts/*.md`), run `parse_heading_brace_attrs`: assign `section.label = labels` (singular!), create `UnitOrigin`, and **call `vibe_ledger::mark_authored_section(&mut origin)`** before pushing!
   - On structural headings (`User Story N`, `Edge Cases`, `Key Entities`, `Assumptions`, `Core Principles` children), register their IDs in `structural_ids` (do NOT call `mark_authored_section` on structural units!); if a `{#...}` suffix is present with disagreeing `id`/`kind`/`key`, emit `INVALID_KEY` / `UNSUPPORTED_CONSTRUCT` Error at the heading line and retain structural identity (matching ID + extra `labels` appends to `section.label`).
3. **Owner-Preamble `@status:` & `@relates:` Metadata + Indented `FR-NNN`/`SC-NNN` Code Fences:**
   - Parse leading `@status:...` / `<status .../>` and `@relates:<verb> <uri>` lines via `parse_owner_meta_line` on section bodies and `FR-NNN` / `SC-NNN` items (excluding metadata lines from `FR-NNN` modal `MUST`/`SHALL` checks and preserving written order before `[verb spec://...]` trailers).
   - Allow indented (2+ spaces or tab) fenced code blocks inside `FR-NNN` / `SC-NNN` continuations in `spec/scan.rs` (without swallowing unindented top-level fences after the item) so `@fact/code:ID` inside an `FR-NNN` item binds its indented fenced code block cleanly!
4. **Precedence-Aware Document Namespace Validation:**
   - Pass all edition-owned structural IDs (`USN`, `FR-NNN`, `SC-NNN`, `USN-ACk`, `Edge_Cases`, `Key_Entities`, `Assumptions`, `Core Principles` children, and any structural title ID) in `structural_ids` to `validate_document_namespace` on every lowered SpecKit document so structural IDs always win even if an authored `@fact:FR-001` or `{#FR-001}` appeared earlier in the file!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + `wc -l < 600` on every modified/created `.rs` file.
2. All 4 focused witnesses in `crates/vibe-dialect/tests/speckit_vibe_specdoc.rs` (`USD-03.md`) pass.
3. `TMPDIR=/tmp cargo test --locked -p vibe-dialect`
4. `TMPDIR=/tmp cargo check --locked -p vibe-dialect --all-targets`
5. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
6. Clean commit on `usd/USD-03` (no `git push`).

Report commit SHA, branch, physical line counts of all modified/created `.rs` files, and exact test counts.
