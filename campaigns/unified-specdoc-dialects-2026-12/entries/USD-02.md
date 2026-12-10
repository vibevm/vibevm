# Entry USD-02 — OpenSpec 2.2 Unified Vibe SpecDoc Lowering, Owner Metadata, Tombstone Collision Guard & Patch/Digest Verification

**Wave:** 2a (branch `usd/USD-02`, `vibevm-builder-6`, parallel with `USD-03` & `USD-04`)
**Depends on:** `USD-01` merged on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-VIBESPECDOC-ENRICHMENT`

## Allowed Write Area (Strictly Disjoint From `USD-03` & `USD-04`!)
- `crates/vibe-dialect/src/openspec/**` (create helper submodules under `openspec/` if needed so `change/delta.rs` 483 lines and all other `.rs` files stay strictly `< 600`!)
- `crates/vibe-dialect/tests/openspec_*.rs` (including new `crates/vibe-dialect/tests/openspec_vibe_specdoc.rs`)

**FORBIDDEN:** `crates/vibe-specdoc/**`, `crates/vibe-dialect/src/{blocks,recipe,vibe_ledger,lib,manifest,patch}.rs`, `crates/vibe-dialect/src/speckit/**`, `crates/vibe-dialect/tests/speckit_*`, `crates/vibe-facts/**`, `crates/vibe-check/**`, `crates/vibe-workspace/**`, `crates/vibe-requirements/**`, `crates/vibe-trace/**`, `crates/vibe-cli/**`.

## Required Deliverables
1. **Rich Body Lowering & Physical `fact_origins` Across OpenSpec 2.2:**
   - Switch OpenSpec body lowering (`lex.rs::lines_to_blocks`, `baseline.rs`, `baseline/requirement.rs`, `change/document.rs`, `archive.rs`) to `lower_blocks_with_origins`, using each run's physical start line so elapsed lines after blank/omitted metadata lines map accurately, and populate `LoweredDocument.fact_origins` (`Vec<DialectFactOrigin>`).
   - Keep `@fact/code:ID` + immediately-following fenced code block in one contiguous run passed to `lower_blocks_with_origins`.
2. **Owner-Preamble `@status:` & `@relates:` Metadata (`Purpose`, `Requirement`, `Scenario`, Extra H2s):**
   - Keep `### Requirement: <Name>` and `#### Scenario: <Name>` bare upstream identity headers.
   - Parse leading `@status:...` / `<status .../>` and `@relates:<verb> <uri>` via `parse_owner_meta_line` (duplicate status or invalid metadata → `UNSUPPORTED_CONSTRUCT` Error at exact physical line; omit valid metadata from prose blocks AND from `Purpose` 50-char length and `Requirement` `SHALL`/`MUST` checks!).
3. **Extra Non-Structural H2 Heading Brace Attributes:**
   - Extra non-structural H2 sections in capability specs run `parse_heading_brace_attrs`, assigning `section.label = labels` (singular field on `Section`!) and recording `UnitOrigin`; refuse reserved `Purpose`/`Requirements` or malformed brace attrs with `INVALID_KEY` / `UNSUPPORTED_CONSTRUCT` Error.
4. **Precedence-Aware Document Namespace & Archive Tombstone Collision Guard (`archive.rs` + `mod.rs`):**
   - Add `add_tombstones_checked(doc: &mut SpecDoc, fates: &BTreeMap<String, Fate>, file: &str, fact_origins: &[DialectFactOrigin], diagnostics: &mut Vec<Diagnostic>)`: keep live-section suppression per `PROP-082#TOMBSTONES-FROM-ARCHIVE`; if a derived tombstone ID collides with a live `DialectFactOrigin`, emit `DUPLICATE_KEY` Error at the fact's `start_line..=end_line` and omit the colliding tombstone.
   - Pass all edition-owned structural IDs (`Purpose`, `Requirements`, requirement & scenario section IDs) in `structural_ids` to `vibe_ledger::validate_document_namespace` on every lowered baseline & change document (running archive-local diagnostics through `archive.rs:190` Info downgrade for closed archive documents).
5. **Patch & `unit_digest` Verification:**
   - Prove `ADDED`, `MODIFIED` (plain→rich, rich→rich, rich→plain), `REMOVED`, and `RENAMED` requirements with `@status:`, `@relates:`, `##FACT` / `@fact:ID`, `@fact/code:ID` + fenced code, list/task/table/quote facts, and scenario facts patch cleanly, move `unit_digest` on semantic edits, pass `PATCH-POST-VERIFY`, and satisfy `from_xml(&to_xml(&doc)) == Ok(doc)`.

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + all modified/created `.rs` files `< 600` physical lines.
2. Focused tests in `crates/vibe-dialect/tests/openspec_vibe_specdoc.rs`:
   - `vanilla_openspec_corpora_and_upstream_recordings_unchanged`
   - `openspec_purpose_requirement_and_scenario_enrich_facts_code_facts_status_and_relations`
   - `openspec_extra_h2_brace_attributes_and_reserved_id_refusal`
   - `openspec_document_and_tombstone_id_collisions_report_duplicate_key_and_keep_valid_xml`
   - `openspec_patch_and_post_verify_preserve_and_hash_rich_vibe_facts`
3. `TMPDIR=/tmp cargo test --locked -p vibe-dialect`
4. `TMPDIR=/tmp cargo check --locked -p vibe-dialect --all-targets`
5. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
6. Clean commit on `usd/USD-02` (zero AI attribution, NO `git push`).
