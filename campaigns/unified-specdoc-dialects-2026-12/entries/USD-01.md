# Entry USD-01 — `vibe-specdoc` Dialect Fragment Adapter & `vibe-dialect` Enriched Block Lowering, Fact Origins, and Unified ID Ledger

**Wave:** 1 (branch `usd/USD-01`, `vibevm-builder-6`)
**Depends on:** Mode 2 spec-anchor commit on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS`

## Allowed Write Area
- `crates/vibe-specdoc/src/lib.rs` *(declare `pub mod dialect_fragment;`)*
- `crates/vibe-specdoc/src/dialect_fragment.rs` *(new; split into `dialect_fragment/*.rs` if needed to stay strictly `< 600` lines)*
- `crates/vibe-specdoc/src/dialect_fragment_tests.rs` *(new)*
- `crates/vibe-specdoc/src/md_attrs.rs` *(only if exposing existing `pub(crate)` helpers to `dialect_fragment.rs`, keep `< 600`)*
- `crates/vibe-dialect/src/lib.rs` *(re-export `FactOrigin`, `vibe_ledger`)*
- `crates/vibe-dialect/src/recipe.rs` *(add `FactOrigin` + `pub fact_origins: Vec<FactOrigin>` on `LoweredDocument`)*
- `crates/vibe-dialect/src/blocks.rs` *(add `LoweredBlocks` & `lower_blocks_with_origins`, remove `Opaque::FactToken`, delegate Vibe-directive carriers to `vibe_specdoc::dialect_fragment`)*
- `crates/vibe-dialect/src/vibe_ledger.rs` *(new: `collect_live_ids`, `validate_document_namespace` + unit tests)*
- `crates/vibe-dialect/tests/blocks_lowering.rs` *(replace `Opaque::FactToken` test with rich Vibe fact + malformed refusal + vanilla differential witnesses)*
- `crates/vibe-dialect/tests/blocks_containers.rs` *(replace `Opaque::FactToken` container test with rich list/task/table/quote fact + malformed refusal witnesses)*
- `crates/vibe-dialect/tests/vibe_fragment_tests.rs` *(new)*
- Minimal 1-line `fact_origins: Vec::new()` struct-literal compatibility updates ONLY (Wave 2 populates them):
  - `crates/vibe-dialect/src/openspec/mod.rs`
  - `crates/vibe-dialect/src/openspec/change/document.rs`
  - `crates/vibe-dialect/src/speckit/constitution.rs`
  - `crates/vibe-dialect/src/speckit/other.rs`
  - `crates/vibe-dialect/src/speckit/spec.rs`
  - `crates/vibe-dialect/tests/patch_edits.rs`
  - `crates/vibe-dialect/tests/render_tree.rs`
  - `crates/vibe-dialect/tests/recipe_contract.rs` *(if it constructs `LoweredDocument`)*

## Required Deliverables
1. **`vibe_specdoc::dialect_fragment` (`crates/vibe-specdoc/src/dialect_fragment.rs`):**
   - Implement the exact frozen signatures in `CONTRACT.md` §1 (`FragmentFactOrigin`, `FragmentIssueKind`, `FragmentIssue`, `OwnerMetaLine`, `HeadingBraceOutcome`, `parse_owner_meta_line`, `parse_heading_brace_attrs`, `has_vibe_carrier_directive`, `lower_vibe_carrier`) built directly over `progress_core::parse` and `md_attrs` (zero duplicate grammar!).
   - `has_vibe_carrier_directive`:
     - Returns `true` ONLY when a representable paragraph, list (including GFM task boxes `- [ ]` / `- [x]` / `- [X]`), table, or single-paragraph blockquote contains a genuine Vibe fact definition (`##ID`, `@fact:ID`, `@fact/<type>:ID` at carrier/item/cell start), whole-unit status (`@status:...`, valid stage shorthand `@<stage>[/<state>]` at first post-anchor or last token, point `<status .../>`), `@requires:...`, or a malformed committed Vibe directive (`@fact...`, `@status...`, `@requires...`).
     - Returns `false` for inline backticked `` `@fact:X` ``, `@alice`, `@fission-ai/openspec`, `@param`, email addresses, `## Heading` (with space), mid-prose `see ##ID`, and JSON `{"k":"{#v}"}`!
   - `lower_vibe_carrier`:
     - Parses paragraphs, lists (restoring `[ ]`/`[x]`/`[X]` task boxes at item text head after anchor detection!), tables, single-paragraph quotes, and `@fact/code:ID` + `following_fence` (producing carrier `Unit` with `Fact` AND `Block::Fence { lang, fact: Some(id), text }` with `consumed_following_fence = true`).
     - Returns structured `Err(Vec<FragmentIssue>)` with accurate 1-based `local_start_line..=local_end_line` on invalid fact ID (`InvalidId`), intra-fragment duplicate ID (`DuplicateId`), unknown `@fact/<type>`, `@fact/code` without `following_fence`, marked unanchored unit/cell, duplicate status, invalid `@status:` vocabulary, invalid `@requires:` or missing status owner, or swallowed qualified `@fact:` definition.
2. **Enriched `vibe_dialect::blocks` (`blocks.rs`):**
   - Preserve `lower_blocks` signature and add `lower_blocks_with_origins` (`CONTRACT.md` §2.2).
   - Vanilla blocks (`!has_vibe_carrier_directive`) take the exact existing CommonMark mapper (HTML, embedded headings, 4-space indented code, thematic breaks, and unrepresentable vanilla containers keep `opaque-block` Info).
   - Vibe-directive blocks call `lower_vibe_carrier` (passing the immediately-following top-level `CodeBlockKind::Fenced` when present), shift `local_*_line` by `first_line + local - 1`, and on `Err(issues)` emit `INVALID_KEY` / `DUPLICATE_KEY` / `UNSUPPORTED_CONSTRUCT` (`Severity::Error`) and keep the raw block as `Block::Fence { lang: Some("text"), fact: None, text }` without adding `opaque-block`.
3. **`FactOrigin` & `vibe_ledger::validate_document_namespace` (`recipe.rs` + `vibe_ledger.rs`):**
   - Add `FactOrigin` and `LoweredDocument.fact_origins: Vec<FactOrigin>` while keeping `LoweredDocument.units` and `LOWERED.toml` schema 1 section-only!
   - Implement `collect_live_ids` and `validate_document_namespace` (`CONTRACT.md` §2.3) guaranteeing `vibe_specdoc::from_xml(&vibe_specdoc::to_xml(&doc)) == Ok(doc.clone())` even after demoting duplicate IDs!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + all modified/created `.rs` files `< 600` physical lines.
2. Focused new tests: `vanilla_blocks_and_decoys_remain_byte_identical`, `rich_paragraph_list_task_table_quote_and_code_facts_lower_and_roundtrip_xml`, `malformed_vibe_directives_emit_closed_codes_with_physical_lines`, `document_id_ledger_demotes_collisions_keeping_valid_xml`, `owner_meta_and_heading_brace_parsers`.
3. `TMPDIR=/tmp cargo test --locked -p vibe-specdoc`
4. `TMPDIR=/tmp cargo test --locked -p vibe-dialect`
5. `TMPDIR=/tmp cargo check --locked --workspace --all-targets`
6. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
7. Clean commit on `usd/USD-01` (zero AI attribution, NO `git push`).
