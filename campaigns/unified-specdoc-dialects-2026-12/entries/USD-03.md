# Entry USD-03 — SpecKit 1.4 Unified Vibe SpecDoc Lowering, Heading Attributes, Owner Metadata & FR Code-Fence Continuations

**Wave:** 2b (branch `usd/USD-03`, `vibevm-builder-7`, parallel with `USD-02` & `USD-04`)
**Depends on:** `USD-01` merged on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-083#SPECKIT-VIBESPECDOC-ENRICHMENT`

## Allowed Write Area (Strictly Disjoint From `USD-02` & `USD-04`!)
- `crates/vibe-dialect/src/speckit/**` (`mod.rs`, `lex.rs`, `lex_tests.rs`, `body.rs`, `spec.rs`, `spec/scan.rs`, `constitution.rs`, `other.rs`, `questions.rs`, `tasks.rs`, `rules.rs`)
- `crates/vibe-dialect/tests/speckit_*.rs` (and new `crates/vibe-dialect/tests/speckit_vibe_specdoc.rs`)

**FORBIDDEN:** `crates/vibe-specdoc/**`, `crates/vibe-dialect/src/{blocks,recipe,vibe_ledger,lib,manifest,patch}.rs`, `crates/vibe-dialect/src/openspec/**`, `crates/vibe-dialect/tests/openspec_*`, `crates/vibe-facts/**`, `crates/vibe-check/**`, `crates/vibe-workspace/**`, `crates/vibe-requirements/**`, `crates/vibe-trace/**`, `crates/vibe-cli/**`.

## Required Deliverables
1. **Rich Body Lowering & Physical `fact_origins` Across All SpecKit Documents (`body.rs`, `spec.rs`, `constitution.rs`, `other.rs`):**
   - Switch both `lower_blocks` call sites in `speckit/body.rs` (section body slices and stripped `FR-NNN` / `SC-NNN` / scenario item text) to `lower_blocks_with_origins`, preserving exact 1-based physical file line numbers across blanked structural lines and stripped item prefixes/indentations!
   - Collect all `FactOrigin`s into `LoweredDocument.fact_origins` across `constitution.md`, `specs/<feature>/spec.md`, and all plain feature docs (`plan.md`, `tasks.md`, `research.md`, `data-model.md`, `quickstart.md`, `contracts/*.md`).
   - Keep `questions.rs` containing-unit association strictly section-only (`LoweredDocument.units`) and `tasks.rs` work-item extraction (`- [ ] T001 ...`) 100% unchanged!
2. **Heading `{#id kind=... key="..." label="..."}` Brace Attributes (`lex.rs`, `body.rs`, `spec.rs`, `constitution.rs`, `other.rs`):**
   - On non-structural headings (non-special H2/H3 in `spec.md` & `constitution.md`, and H2–H6 in plain docs), parse trailing `{#id ...}` via `parse_heading_brace_attrs`:
     - Valid `Parsed` sets `Section.{id: Some(id), title: clean_title, kind, key, labels}` and records a `UnitOrigin` (`start_line..=end_line`, empty `attrs`)!
     - `Invalid` emits `UNSUPPORTED_CONSTRUCT` (`Severity::Error`) at the heading's physical line and keeps the heading anonymous with its original title.
   - On structural headings (`### User Story N - ... (Priority: Pn)`, `### Edge Cases`, `### Key Entities`, `### Assumptions`, `### ...` directly under `## Core Principles` in `constitution.md`):
     - If no `{#...}` suffix is present, behavior is 100% unchanged.
     - If a `{#...}` suffix is present, allow it ONLY when its `id` (and any explicit `kind`/`key`) matches the edition's structural values (appending any extra `labels`); otherwise emit `INVALID_KEY` / `UNSUPPORTED_CONSTRUCT` (`Severity::Error`) at the heading line and retain the edition's structural identity.
3. **Owner-Preamble `@status:` & `@relates:` Metadata on Sections and `FR-NNN` / `SC-NNN` Items:**
   - Parse leading `@status:...` / `<status .../>` and `@relates:<verb> <uri>` lines via `parse_owner_meta_line` at the start of section bodies and `FR-NNN` / `SC-NNN` item bodies (preserving authored relation order before trailing `[verb spec://...]` trailers, emitting `UNSUPPORTED_CONSTRUCT` Error on duplicate status or malformed `@relates:`, and excluding metadata lines from `FR-NNN` modal `MUST`/`SHALL` checks so metadata alone never satisfies `MUST`/`SHALL`!).
4. **Indented Fenced Code Blocks Inside `FR-NNN` / `SC-NNN` Continuations (`spec/scan.rs`):**
   - Watch `spec/scan.rs` (`494` lines — extract helper submodule if needed to stay strictly `< 600` lines!): allow indented (2+ spaces or tab) fenced code blocks inside an `FR-NNN` / `SC-NNN` continuation item (without swallowing unindented top-level fences after the item) so `@fact/code:ID` inside an `FR-NNN` item binds its indented fenced code block cleanly!
5. **Unified Document Namespace Validation:**
   - Run `vibe_ledger::validate_document_namespace` on every lowered SpecKit document (`constitution`, `spec`, and plain feature docs) so any duplicate ID (e.g. `@fact:FR-001` colliding with item `FR-001` in the same `spec.md`, while allowing `FR-001` in two *different* feature `spec.md` files!) emits `DUPLICATE_KEY` Error and demotes the duplicate so `from_xml(to_xml(&doc)) == Ok(doc)` always holds!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + all modified/created `.rs` files `< 600` physical lines (watch `spec/scan.rs`!).
2. Focused new tests in `crates/vibe-dialect/tests/speckit_vibe_specdoc.rs`:
   - `vanilla_speckit_corpora_questions_and_tasks_unchanged`
   - `speckit_constitution_spec_and_plain_docs_enrich_facts_code_facts_status_relations_and_heading_attrs`
   - `speckit_fr_continuation_indented_code_fact_binds_fence_cleanly`
   - `speckit_same_doc_id_collision_refuses_while_cross_feature_fr_passes`
3. `TMPDIR=/tmp cargo test --locked -p vibe-dialect`
4. `TMPDIR=/tmp cargo check --locked -p vibe-dialect --all-targets`
5. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
6. Clean commit on `usd/USD-03` (zero AI attribution, NO `git push`).
