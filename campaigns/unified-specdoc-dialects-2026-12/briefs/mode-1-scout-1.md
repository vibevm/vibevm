##subagent-quiet-clause

# Mode 1 Scout 1 Brief — `vibe-specdoc` / `progress-core` Frontend & `vibe-dialect` OpenSpec (`openspec/2.2`) Lowering + Text Patcher

**Role:** Mode 1 Read-Only Audit Scout 1 (`unified-specdoc-dialects-2026-12`)
**Pinned Base Revision:** `3c3fa7e559e5728e1fecd785eccb2898359d19cc`
**Output Report Path (ONLY file you may write):** `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/audit/raw/scout-1-specdoc-and-openspec.md`

## Rules
- **Do NOT read** `vibevm/vibespecs/boot/**` (the 145k boot lane).
- **Read-only audit:** Do NOT edit any product file, do NOT run `cargo build` or `cargo test`, and do NOT create any git commit.
- Read `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/VISION.md`, then inspect the relevant Rust & spec files under:
  - `crates/vibe-specdoc/src/**` (especially `md_in.rs`, `md_in/**`, `md_attrs.rs`, `doc.rs`, `unit_digest.rs`, `xml_out.rs`, `md_in_tests.rs`)
  - `crates/progress-core/src/**` (how `parse_document` parses facts, code facts, markers, statuses, line offsets, issues)
  - `crates/vibe-dialect/src/{lib.rs,blocks.rs,diagnostic.rs,diagnostic/**,recipe.rs,patch.rs,manifest.rs}`
  - `crates/vibe-dialect/src/openspec/**` (`mod.rs`, `lex.rs`, `rules.rs`, `baseline.rs`, `baseline/**`, `change.rs`, `change/**`, `archive.rs`, `patch.rs`)
  - `vibevm/vibespecs/common/{PROP-045*,PROP-078*,PROP-079*,PROP-080*,PROP-081*,PROP-082*}`

## Six Mandatory Audit Questions (Answer With Exact File:Line Citations & Line Counts)
1. **`vibe-specdoc` Fragment / Body Parsing Surface:**
   - What exact Markdown syntax does `vibe-specdoc::from_markdown` (`md_in.rs` + `md_attrs.rs` + `progress-core`) support today (`{#id ...}`, `##FACT` vs `@fact:ID`, `@fact/code:ID`, `@status:<stage>/<state>` vs `@<stage>/<state>` vs `<status>...</status>`, `relates`, lists, tables, blockquotes, task boxes, fences)?
   - Can `from_markdown` (or a new fragment entry point in `vibe-specdoc`) parse a *sub-slice* of a file starting at `first_line: u32` (with or without sub-headings) and return `(Vec<BlockNode>, Vec<Section>, Vec<Issue>)` with accurate physical line numbers, WITHOUT breaking vanilla CommonMark constructs (e.g., nested lists, indented code blocks, HTML comments, tables, task lists) that existing OpenSpec/SpecKit tests assert? Compare `blocks.rs::lower_blocks` vs `md_in.rs` block-by-block!
2. **`Opaque::FactToken` & Existing `PROP-081` Conformance Tests:**
   - Locate every place and test in `vibe-dialect` and `PROP-081` that asserts `Opaque::FactToken` or `opaque-block` or closed diagnostic codes (`all_codes_are_the_closed_list_in_byte_order`). What must change in `PROP-081` and existing unit tests when Vibe facts become real lowered `Fact` / `Unit` nodes instead of `Opaque::FactToken`, and how should malformed Vibe markup (e.g., invalid fact ID, duplicate ID, unknown `@status`) map onto `vibe-dialect::diagnostic` codes?
3. **OpenSpec Baseline Lowering (`openspec/baseline.rs` & `baseline/requirement.rs`):**
   - Trace how `## Purpose`, `## Requirements`, `### Requirement: <Name>`, `#### Scenario: <Name>`, metadata/relation lines (`relation_line`, `is_metadata_line`), and `rules.rs` currently lower into `SpecDoc` `Section`s and `BlockNode`s.
   - How can an author attach:
     - Vibe facts (`@fact:ID` / `##ID`, `@fact/code:ID`, statuses, relations) inside `## Purpose`, inside a `### Requirement:` body, or inside a `#### Scenario:`?
     - Explicit unit attributes (`{#ID kind=... label=... relates=...}` or a metadata line) to a `### Requirement: <Name>` or `#### Scenario: <Name>` WITHOUT breaking upstream OpenSpec CLI's `### Requirement: <Name>` matching?
4. **OpenSpec Open Changes (`openspec/change/**`) & Delta Operations:**
   - How do `## ADDED / MODIFIED / REMOVED / RENAMED Requirements`, `proposal.md`, `design.md`, and `tasks.md` lower into `LoweredChange` (`operations`, `PayloadUnit`, `work_items`)?
   - When an `ADDED` or `MODIFIED` requirement in `openspec/changes/<chg>/specs/<cap>/spec.md` contains Vibe facts (`@fact:ID`, `@status:...`, `@fact/code:ID`, `relates`), does `PayloadUnit` / `SpecDoc` XML serialization (`to_xml` in lowered mirrors!) and `unit_digest` carry all nested facts/sections losslessly?
5. **OpenSpec Text Patcher (`openspec/patch.rs`) & Archive Tombstones (`openspec/archive.rs`):**
   - Trace `openspec/patch.rs` line by line: when `vibe change apply` folds an `ADDED` / `MODIFIED` / `REMOVED` / `RENAMED` operation back into `openspec/specs/<cap>/spec.md` as Markdown text, how does it locate the target requirement range, rewrite bytes, and run `PATCH-POST-VERIFY` (`PlannedDigest` comparison after re-lowering)?
   - Will Vibe facts / `@status:` / `{#id}` inside `ADDED` or `MODIFIED` requirements survive `openspec/patch.rs` byte-accurately AND pass `PATCH-POST-VERIFY` digest verification? Flag any discrepancy!
6. **Candidate File Inventory & Physical Line Counts:**
   - Measure exact `wc -l` physical line counts of every candidate `.rs` file in `vibe-specdoc` and `vibe-dialect/src/{*,openspec/**}` and list all existing test functions covering them, plus concrete Mode 3 behavioral witnesses required.

Write the complete report to `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/audit/raw/scout-1-specdoc-and-openspec.md` and report completion.
