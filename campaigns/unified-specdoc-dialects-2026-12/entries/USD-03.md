# Entry USD-03 — SpecKit 1.4 Unified Vibe SpecDoc Lowering, Heading Attributes, Owner Metadata & FR Code-Fence Continuations

**Wave:** 2b (branch `usd/USD-03`, `vibevm-builder-7`, parallel with `USD-02` & `USD-04`)
**Depends on:** `USD-01` merged on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-083#SPECKIT-VIBESPECDOC-ENRICHMENT`

## Allowed Write Area (Strictly Disjoint From `USD-02` & `USD-04`!)
- `crates/vibe-dialect/src/speckit/**` (extract continuation helper submodule if `spec/scan.rs` 494 lines grows near 600 — keep every `.rs` file strictly `< 600`!)
- `crates/vibe-dialect/tests/speckit_*.rs` (including new `crates/vibe-dialect/tests/speckit_vibe_specdoc.rs`)

**FORBIDDEN:** `crates/vibe-specdoc/**`, `crates/vibe-dialect/src/{blocks,recipe,vibe_ledger,lib,manifest,patch}.rs`, `crates/vibe-dialect/src/openspec/**`, `crates/vibe-dialect/tests/openspec_*`, `crates/vibe-facts/**`, `crates/vibe-check/**`, `crates/vibe-workspace/**`, `crates/vibe-requirements/**`, `crates/vibe-trace/**`, `crates/vibe-cli/**`.

## Required Deliverables
1. **Rich Body Lowering & Physical `fact_origins` Across SpecKit 1.4:**
   - Switch both `lower_blocks` call sites in `speckit/body.rs` (section body slices and stripped `FR-NNN` / `SC-NNN` / scenario item text) to `lower_blocks_with_origins`, preserving exact 1-based physical file line numbers across blanked lines, omitted metadata lines, and stripped prefixes/indentations, and populate `LoweredDocument.fact_origins` (`Vec<DialectFactOrigin>`).
   - Keep `questions.rs` containing-unit association strictly section-only (`LoweredDocument.units`) and `tasks.rs` work-item extraction (`- [ ] T001 ...`) 100% unchanged.
2. **Heading `{#id kind=... key="..." label="..."}` Brace Attributes:**
   - On non-structural headings (non-special H2/H3 in `spec.md` & `constitution.md`, and H2–H6 in plain docs `plan.md`, `tasks.md`, `research.md`, `data-model.md`, `quickstart.md`, `contracts/*.md`), run `parse_heading_brace_attrs`, assigning `section.label = labels` (singular field!) and recording a `UnitOrigin`.
   - On structural headings (`User Story N`, `Edge Cases`, `Key Entities`, `Assumptions`, `Core Principles` children), register their IDs in `structural_ids`; if a `{#...}` suffix is present with disagreeing `id`/`kind`/`key`, emit `INVALID_KEY` / `UNSUPPORTED_CONSTRUCT` Error and retain structural identity (matching ID + extra `labels` appends to `section.label`).
3. **Owner-Preamble `@status:` & `@relates:` Metadata on Sections and `FR-NNN` / `SC-NNN` Items:**
   - Parse leading `@status:...` / `<status .../>` and `@relates:<verb> <uri>` lines via `parse_owner_meta_line` on section bodies and `FR-NNN` / `SC-NNN` items (excluding metadata lines from `FR-NNN` modal `MUST`/`SHALL` checks and preserving written order before trailing `[verb spec://...]` trailers).
4. **Indented Fenced Code Blocks Inside `FR-NNN` / `SC-NNN` Continuations:**
   - Allow indented (2+ spaces or tab) fenced code blocks inside `FR-NNN` / `SC-NNN` continuations in `spec/scan.rs` (without swallowing unindented top-level fences after the item) so `@fact/code:ID` inside an `FR-NNN` item binds its indented fenced code block cleanly.
5. **Precedence-Aware Document Namespace Validation:**
   - Pass all edition-owned structural IDs (`USN`, `FR-NNN`, `SC-NNN`, `USN-ACk`, `Edge_Cases`, `Key_Entities`, `Assumptions`, `Core Principles` children, and any structural title ID) in `structural_ids` to `vibe_ledger::validate_document_namespace` on every lowered SpecKit document so structural IDs always win even if an authored `@fact:FR-001` appeared earlier in the file!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + all modified/created `.rs` files `< 600` physical lines.
2. Focused tests in `crates/vibe-dialect/tests/speckit_vibe_specdoc.rs`:
   - `vanilla_speckit_corpora_questions_and_tasks_unchanged`
   - `speckit_constitution_spec_and_plain_docs_enrich_facts_code_facts_status_relations_and_heading_attrs`
   - `speckit_fr_continuation_indented_code_fact_binds_fence_cleanly`
   - `speckit_structural_id_precedence_both_orders_and_cross_feature_fr_passes`
3. `TMPDIR=/tmp cargo test --locked -p vibe-dialect`
4. `TMPDIR=/tmp cargo check --locked -p vibe-dialect --all-targets`
5. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
6. Clean commit on `usd/USD-03` (zero AI attribution, NO `git push`).
