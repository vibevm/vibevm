# Entry USD-01 — `vibe-specdoc` Dialect Fragment Adapter & `vibe-dialect` Enriched Block Lowering, `DialectFactOrigin`, and Precedence-Aware ID Ledger

**Wave:** 1 (branch `usd/USD-01`, `vibevm-builder-6`)
**Depends on:** Gate F Rev 2 commit on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS`

## Allowed Write Area
- `crates/vibe-specdoc/src/lib.rs` *(declare `pub mod dialect_fragment;`)*
- `crates/vibe-specdoc/src/dialect_fragment.rs` + `crates/vibe-specdoc/src/dialect_fragment/**` *(new; keep every `.rs` file `< 600` lines)*
- `crates/vibe-specdoc/src/dialect_fragment_tests.rs` *(new)*
- `crates/vibe-specdoc/src/md_attrs.rs` *(only if widening helper visibility to `pub(crate)`, keep `< 600`)*
- `crates/vibe-specdoc/src/{md_in.rs,md_in/**}` *(ONLY if narrowly extracting shared `pub(crate)` carrier conversion helpers to avoid code duplication; `md_in.rs` is 556 lines — keep strictly `< 590`! Do NOT touch `doc.rs`!)*
- `crates/vibe-dialect/src/lib.rs` *(re-export `DialectFactOrigin`, `vibe_ledger`)*
- `crates/vibe-dialect/src/recipe.rs` *(add `DialectFactOrigin` + `pub fact_origins: Vec<DialectFactOrigin>` on `LoweredDocument`)*
- `crates/vibe-dialect/src/blocks.rs` *(add `LoweredBlocks` & `lower_blocks_with_origins`, remove `Opaque::FactToken`, delegate Vibe-directive carriers to `vibe_specdoc::dialect_fragment`)*
- `crates/vibe-dialect/src/vibe_ledger.rs` *(new: `validate_document_namespace` with structural-ID precedence + unit tests)*
- `crates/vibe-dialect/tests/blocks_lowering.rs`
- `crates/vibe-dialect/tests/blocks_containers.rs`
- `crates/vibe-dialect/tests/vibe_fragment_tests.rs` *(new)*
- Exact 7 `LoweredDocument` struct-literal compatibility updates (`fact_origins: Vec::new()`):
  - `crates/vibe-dialect/src/openspec/mod.rs`
  - `crates/vibe-dialect/src/openspec/change/document.rs`
  - `crates/vibe-dialect/src/speckit/constitution.rs`
  - `crates/vibe-dialect/src/speckit/other.rs`
  - `crates/vibe-dialect/src/speckit/spec.rs`
  - `crates/vibe-dialect/tests/patch_edits.rs`
  - `crates/vibe-dialect/tests/render_tree.rs`

## Required Deliverables
1. **`vibe_specdoc::dialect_fragment` (`CONTRACT.md` §1):**
   - Implement `FragmentFactOrigin`, `FragmentIssueKind`, `FragmentIssue`, `OwnerMetaLine`, `HeadingBraceOutcome`, `parse_owner_meta_line`, `parse_heading_brace_attrs`, `has_vibe_carrier_directive`, and `lower_vibe_carrier` using `crate::doc::{Block, Relation, StatusEl, UnitKind}`, `crate::md_attrs::{heading_attrs, parse_status_line, relation_line}`, and `progress_core::parse::parse_document` (zero duplicate grammar!).
   - `has_vibe_carrier_directive`: returns `true` ONLY for genuine Vibe fact definitions (`##ID`, `@fact:ID`, `@fact/<type>:ID`), whole-unit statuses (`@status:...`, valid stage shorthand `@<stage>[/<state>]` at first post-anchor or last token, point `<status .../>`), `@requires:...`, or malformed committed Vibe directives (`@fact...`, `@status...`, `@requires...`); returns `false` for `` `@fact:X` ``, `@alice`, `@fission-ai/openspec`, `@param`, emails, `## Heading` (with space), mid-prose `see ##ID`, and JSON `{"k":"{#v}"}`.
   - `lower_vibe_carrier`: lowers paragraphs, lists (restoring GFM `[ ]`/`[x]`/`[X]` task boxes at item text head!), tables, single-paragraph quotes, and `@fact/code:ID` + `following_fence`, returning `Err(Vec<FragmentIssue>)` with 1-based local line ranges on any malformed directive.
2. **Enriched `vibe_dialect::blocks` (`CONTRACT.md` §2.2):**
   - Keep `lower_blocks` signature and add `lower_blocks_with_origins`.
   - Vanilla blocks fast-path identically (HTML, embedded headings, 4-space indented code, thematic breaks, and unrepresentable vanilla containers keep `opaque-block` Info).
   - Vibe-directive blocks call `lower_vibe_carrier`, shift physical lines by `first_line + local - 1`, and on `Err(issues)` emit `INVALID_KEY` / `DUPLICATE_KEY` / `UNSUPPORTED_CONSTRUCT` (`Severity::Error`, explicit `Some(line)`, `address: None`, `fix: None`) and retain the raw block as `Block::Fence { lang: Some("text".into()), fact: None, text }` without `opaque-block`.
3. **`DialectFactOrigin` & Precedence-Aware `validate_document_namespace` (`CONTRACT.md` §2.1 & §2.3):**
   - Add `DialectFactOrigin` and `LoweredDocument.fact_origins: Vec<DialectFactOrigin>`, keeping `LoweredDocument.units` and `LOWERED.toml` schema 1 section-only!
   - Implement `validate_document_namespace` with exact precedence law (`structural_ids` ALWAYS win regardless of encounter order; otherwise earlier physical occurrence wins; demoting a losing fact clears ONLY its own `Unit.fact`, its own immediately-following bound `Fence.fact`, and its own `DialectFactOrigin` occurrence; `from_xml(&to_xml(doc)) == Ok(doc.clone())` ALWAYS holds!).

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + every modified/created `.rs` file `< 600` physical lines.
2. Focused witnesses:
   - `vanilla_blocks_and_decoys_remain_byte_identical`
   - `rich_paragraph_list_task_table_quote_and_code_facts_lower_and_roundtrip_xml`
   - `malformed_vibe_directives_emit_closed_codes_with_physical_lines`
   - `document_id_ledger_structural_precedence_both_orders_and_duplicate_code_facts`
   - `owner_meta_and_heading_brace_parsers`
3. `TMPDIR=/tmp cargo test --locked -p vibe-specdoc`
4. `TMPDIR=/tmp cargo test --locked -p vibe-dialect`
5. `TMPDIR=/tmp cargo check --locked --workspace --all-targets`
6. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
7. Clean commit on `usd/USD-01` (zero AI attribution, NO `git push`).
