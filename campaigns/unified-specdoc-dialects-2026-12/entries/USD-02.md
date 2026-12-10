# Entry USD-02 — OpenSpec 2.2 Unified Vibe SpecDoc Lowering, Owner Metadata, Tombstone Collision Guard & Patch/Digest Verification

**Wave:** 2a (branch `usd/USD-02`, `vibevm-builder-6`, parallel with `USD-03` & `USD-04`)
**Depends on:** `USD-01` merged on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-VIBESPECDOC-ENRICHMENT`

## Allowed Write Area (Strictly Disjoint From `USD-03` & `USD-04`!)
- `crates/vibe-dialect/src/openspec/**` (`mod.rs`, `lex.rs`, `baseline.rs`, `baseline/**`, `rules.rs`, `change.rs`, `change/**`, `archive.rs`, `patch.rs`)
- `crates/vibe-dialect/tests/openspec_*.rs` (and new `crates/vibe-dialect/tests/openspec_vibe_specdoc.rs`)

**FORBIDDEN:** `crates/vibe-specdoc/**`, `crates/vibe-dialect/src/{blocks,recipe,vibe_ledger,lib,manifest,patch}.rs`, `crates/vibe-dialect/src/speckit/**`, `crates/vibe-dialect/tests/speckit_*`, `crates/vibe-facts/**`, `crates/vibe-check/**`, `crates/vibe-workspace/**`, `crates/vibe-requirements/**`, `crates/vibe-trace/**`, `crates/vibe-cli/**`.

## Required Deliverables
1. **Rich Body Lowering & `fact_origins` Propagation Across OpenSpec 2.2:**
   - Switch OpenSpec body lowering (`lex.rs::lines_to_blocks` / `baseline.rs` / `baseline/requirement.rs` / `change/document.rs` / `archive.rs`) to `lower_blocks_with_origins` and collect all `FactOrigin`s into `LoweredDocument.fact_origins` for baseline capability docs, open change delta docs, and archived change docs.
   - Ensure `@fact/code:ID` followed by a fenced code block inside `## Purpose`, `### Requirement:`, or `#### Scenario:` stays in one contiguous run passed to `lower_blocks_with_origins` (do NOT split a paragraph and its immediately-following fenced code block into separate `lower_blocks_with_origins` calls unless an omitted/structural line intervenes!).
2. **Owner-Preamble `@status:` & `@relates:` Metadata (`Purpose`, `Requirement`, `Scenario`, Extra H2s):**
   - Keep `### Requirement: <Name>` and `#### Scenario: <Name>` headers bare upstream identity strings (`CONTRACT.md` §3.1 — do NOT strip `{#...}` from `### Requirement:` or `#### Scenario:`).
   - At the start of `## Purpose`, `### Requirement: <Name>`, `#### Scenario: <Name>`, and extra H2 bodies (before the first non-metadata prose line or child heading; blank lines permitted):
     - Parse `@status:...` / point `<status .../>` via `parse_owner_meta_line`: sets `section.status` (duplicate status on the same section → `UNSUPPORTED_CONSTRUCT` Error at physical line).
     - Parse `@relates:<verb> <uri>` via `parse_owner_meta_line`: appends to `section.relations` in written source order alongside existing `**Refines**:` / `**References**:` / `**Supersedes**:` / `**Serves**:` lines (malformed `@relates:` → `UNSUPPORTED_CONSTRUCT` Error at physical line).
     - Exclude valid metadata lines from body blocks AND from `rules.rs` `Purpose` 50-char length and `Requirement` modal `SHALL`/`MUST` checks (so metadata alone never satisfies `Purpose` length or `SHALL`/`MUST`!).
3. **Extra Non-Structural H2 Heading Brace Attributes:**
   - Extra H2 sections in capability specs (`baseline.rs`, outside `## Purpose`, `## Requirements`, and forbidden delta H2 names) run `parse_heading_brace_attrs`:
     - Valid `{#id kind=... key="..." label="..."}` sets `Section.{id, title: clean_title, kind, key, labels}` and records a `UnitOrigin` (`start_line..=end_line`)!
     - Reserved IDs (`Purpose`, `Requirements`) or malformed brace attributes report `INVALID_KEY` / `UNSUPPORTED_CONSTRUCT` Error and keep the section anonymous.
4. **Unified Document Namespace & Archive Tombstone Collision Guard (`archive.rs` + `mod.rs`):**
   - In `archive.rs::add_tombstones`: inspect `vibe_ledger::collect_live_ids(&doc)`. Live sections keep the existing `PROP-082#TOMBSTONES-FROM-ARCHIVE` suppression rule; if a derived tombstone ID collides with a live authored **Fact** ID (not a section), emit `DUPLICATE_KEY` Error naming the colliding fact and archived requirement and skip emitting a duplicate XML ID.
   - Run `vibe_ledger::validate_document_namespace` on every lowered OpenSpec baseline and open-change document (downgrading local diagnostics to `Info` for closed archive documents per `PROP-082`).
5. **Patch & `unit_digest` Verification (`openspec/patch.rs` + `openspec_vibe_specdoc.rs`):**
   - Verify that `ADDED`, `MODIFIED` (plain→rich, rich→rich, rich→plain), `REMOVED`, and `RENAMED` operations carrying `@status:`, `@relates:`, `##FACT` / `@fact:ID`, `@fact/code:ID` + fenced code blocks, list/task/table/quote facts, and scenario facts patch cleanly through `openspec/patch.rs`, update `unit_digest` on any semantic fact/status/relation/code-fence edit, pass `PATCH-POST-VERIFY`, and round-trip `from_xml(to_xml(&doc)) == Ok(doc)`.

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + all modified/created `.rs` files `< 600` physical lines.
2. Focused new tests in `crates/vibe-dialect/tests/openspec_vibe_specdoc.rs`:
   - `vanilla_openspec_corpora_and_upstream_recordings_unchanged`
   - `openspec_purpose_requirement_and_scenario_enrich_facts_code_facts_status_and_relations`
   - `openspec_extra_h2_brace_attributes_and_reserved_id_refusal`
   - `openspec_document_and_tombstone_id_collisions_report_duplicate_key_and_keep_valid_xml`
   - `openspec_patch_and_post_verify_preserve_and_hash_rich_vibe_facts`
3. `TMPDIR=/tmp cargo test --locked -p vibe-dialect`
4. `TMPDIR=/tmp cargo check --locked -p vibe-dialect --all-targets`
5. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
6. Clean commit on `usd/USD-02` (zero AI attribution, NO `git push`).
