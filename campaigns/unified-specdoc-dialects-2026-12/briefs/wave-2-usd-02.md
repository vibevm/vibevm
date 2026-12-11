##subagent-quiet-clause

# Worker Brief — Wave 2a (`USD-02`): OpenSpec 2.2 Unified Vibe SpecDoc Lowering, Owner Metadata, Tombstone Collision Guard & Patch/Digest Verification

**Role:** Mode 3 Implementer for `USD-02` (`unified-specdoc-dialects-2026-12`, parallel with `USD-03` & `USD-04`)
**Pinned Base Revision:** `d4227e936` (already checked out on branch `usd/USD-02` in `vibevm-builder-6`)
**Target Branch:** `usd/USD-02` (commit locally on `usd/USD-02`; do NOT `git push`)
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-VIBESPECDOC-ENRICHMENT`

## Mandatory Reading (Read ONLY These Docs + Relevant `vibe-dialect` / `vibe-specdoc` Code)
1. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/entries/USD-02.md`

Do NOT read `vibevm/vibespecs/boot/**` (the 145k boot lane).

## Standing Rules
- **Zero AI attribution:** No `Co-authored-by` or AI credit anywhere. Use Conventional Commits (e.g. `feat(dialect): enrich openspec 2.2 with Vibe SpecDoc carriers, metadata and tombstone checks`).
- **No `git push`:** Commit cleanly on `usd/USD-02` only.
- **Strict `< 600` physical lines** on EVERY modified/created `.rs` file (`wc -l <file>` `< 600`). Watch `crates/vibe-dialect/src/openspec/change/delta.rs` (483 lines) — extract helper submodules under `crates/vibe-dialect/src/openspec/` if needed.
- **Zero `unsafe`**, **zero `.unwrap()`/`.expect()` in non-test production code**, keep `cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `cargo xtask conform check` (`0 new`).
- **Environment:** Use `TMPDIR=/tmp` and your worktree's own default `target/` directory (do NOT set `CARGO_TARGET_DIR` to `/data/git/vibevm/target`, because `USD-03` and `USD-04` are building in parallel!).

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

## Authorized Write Area (STRICTLY DISJOINT FROM `USD-03` & `USD-04`)
- `crates/vibe-dialect/src/openspec/**`
- `crates/vibe-dialect/tests/openspec_*.rs` (including new `crates/vibe-dialect/tests/openspec_vibe_specdoc.rs`)

**FORBIDDEN:** `crates/vibe-specdoc/**`, `crates/vibe-dialect/src/{blocks,recipe,vibe_ledger,lib,manifest,patch}.rs`, `crates/vibe-dialect/src/speckit/**`, `crates/vibe-dialect/tests/speckit_*`, `crates/vibe-facts/**`, `crates/vibe-check/**`, `crates/vibe-workspace/**`, `crates/vibe-requirements/**`, `crates/vibe-trace/**`, `crates/vibe-cli/**`.

## Critical Implementation Checkpoints
1. **Rich Body Lowering & Physical `fact_origins`:**
   - Switch OpenSpec body lowering (`lex.rs::lines_to_blocks`, `baseline.rs`, `baseline/requirement.rs`, `change/document.rs`, `archive.rs`) to `lower_blocks_with_origins`, using each run's exact physical start line so elapsed lines after blank/omitted lines map to true 1-based physical lines, and populate `LoweredDocument.fact_origins`!
   - Keep `@fact/code:ID` + immediately-following fenced code block in one contiguous `Text` run passed to `lower_blocks_with_origins`.
2. **Owner-Preamble `@status:` & `@relates:` Metadata:**
   - Keep `### Requirement: <Name>` and `#### Scenario: <Name>` bare upstream identity strings!
   - Parse leading `@status:...` / `<status .../>` and `@relates:<verb> <uri>` via `parse_owner_meta_line` on `## Purpose`, `### Requirement:`, `#### Scenario:`, and extra H2 bodies (before prose/child headings; blank lines permitted). Duplicate status or `Invalid` → `UNSUPPORTED_CONSTRUCT` Error at exact physical line; exclude valid metadata lines from body blocks AND from `Purpose` 50-char length and `Requirement` modal `SHALL`/`MUST` checks!
3. **Extra Non-Structural H2 Heading Brace Attributes (`mark_authored_section`):**
   - Run `parse_heading_brace_attrs` on extra non-structural H2 sections in capability specs (`baseline.rs`): assign `section.label = labels` (singular!), create `UnitOrigin`, and **call `vibe_ledger::mark_authored_section(&mut origin)`** before pushing! Refuse reserved `Purpose`/`Requirements` or malformed brace attrs with `INVALID_KEY` / `UNSUPPORTED_CONSTRUCT` Error.
4. **Precedence-Aware Document Namespace & Archive Tombstone Collision Guard:**
   - Pass all edition-owned structural IDs (`Purpose`, `Requirements`, requirement & scenario section IDs, and any structural title ID) in `structural_ids` to `validate_document_namespace` on every lowered baseline and change document.
   - In `archive.rs`, add `add_tombstones_checked(doc, fates, file, &fact_origins, &mut diagnostics)`: keep live-section suppression per `PROP-082#TOMBSTONES-FROM-ARCHIVE`; if a derived tombstone ID collides with a live `DialectFactOrigin`, emit `DUPLICATE_KEY` (`Severity::Error` on baseline; downgraded in archive space per `archive.rs:190`) at the fact's `start_line..=end_line` and omit the colliding tombstone so XML stays valid!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + `wc -l < 600` on every modified/created `.rs` file.
2. All 5 focused witnesses in `crates/vibe-dialect/tests/openspec_vibe_specdoc.rs` (`USD-02.md`) pass.
3. `TMPDIR=/tmp cargo test --locked -p vibe-dialect`
4. `TMPDIR=/tmp cargo check --locked -p vibe-dialect --all-targets`
5. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
6. Clean commit on `usd/USD-02` (no `git push`).

Report commit SHA, branch, physical line counts of all modified/created `.rs` files, and exact test counts.
