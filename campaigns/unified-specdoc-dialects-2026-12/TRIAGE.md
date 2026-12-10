# Mode 1 Audit Synthesis & Triage — `unified-specdoc-dialects-2026-12`

**VibeSDD Change:** `chg-13ad0ce0c218103374dd575fdb939a00`
**Raw Audits:**
- `audit/raw/scout-1-specdoc-and-openspec.md` (`vibevm-builder-6`, `claude-fable-5-2[1m]`)
- `audit/raw/scout-2-speckit-and-consumers.md` (`vibevm-builder-7`, `claude-fable-5-2[1m]`)
- `audit/raw/cold-skeptic.md` (`vibevm-builder-8`, `claude-fable-5-2[1m]`)

## Key Architectural Decisions Resolving All Mode 1 Findings

1. **Preserve CommonMark Fast-Path; Enrich Vibe Carriers via `vibe-specdoc` (`H1`, `H2`, `H3`, `H4`):**
   - Wholesale replacement of `lower_blocks` with `from_markdown` is REJECTED because it alters vanilla nested/non-1 lists, tables without leading `|`, HTML comments/blocks, thematic breaks, and 4-space indented code.
   - Instead, `lower_blocks_with_origins` keeps `pulldown-cmark` (`Options::ENABLE_TABLES`) top-level block boundaries and fast-paths vanilla blocks unchanged (100% byte-identical XML, origins, diagnostics, and digests across every committed OpenSpec 2.2 and SpecKit 1.4 corpus!).
   - Only representable Paragraphs, Lists (including GFM task items), Tables, and Single-Paragraph Quotes carrying a Vibe directive (`##ID`, `@fact:ID`, `@fact/<type>:ID` + adjacent Fenced Code Block when `type == "code"`, `@status:...`, valid stage shorthand `@<stage>[/<state>]`, `<status .../>`, `@requires:...`) are parsed via `vibe-specdoc`'s shared `progress-core` carrier adapter (`dialect_fragment`), recording 1-based physical `FactOrigin`s (`first_line + local_one_based - 1`).
2. **Edition & Recipe Stability (`H1`, Scout 1 §2, Scout 2 §1):**
   - Zero committed corpus files in `openspec/2.2` or `speckit/1.4` contain Vibe fact tokens (`git grep` verified 0 corpus hits). Keeping `openspec/2.2#1` and `speckit/1.4#1` while amending `PROP-081` (`#UNIFIED-SPECDOC-IN-DIALECTS`), `PROP-082` (`#OPENSPEC-VIBESPECDOC-ENRICHMENT`), and `PROP-083` (`#SPECKIT-VIBESPECDOC-ENRICHMENT`) makes Vibe SpecDoc directives work out-of-the-box in every `openspec/2.2` and `speckit/1.4` project while preserving 100% of existing pins and corpora.
3. **Upstream Identity Headers Stay Bare; Owner Preamble Metadata Enriches Sections (`H5`, Scout 1 §3):**
   - OpenSpec `### Requirement: <Name>` and `#### Scenario: <Name>` (and `REMOVED` / `RENAMED FROM/TO`) and SpecKit `### User Story N`, `- **FR-001**:`, `- **SC-001**:` keep their upstream identity strings intact (never silently stripping `{#...}` from OpenSpec requirement/scenario headers).
   - Section-level `@status:<stage>/<state>` (or `<status .../>`) and ordered `@relates:<verb> spec://...#...` are accepted in the leading owner preamble right under `## Purpose`, `### Requirement:`, `#### Scenario:`, extra H2s, and SpecKit sections / `FR-NNN` / `SC-NNN` items (excluded from modal `SHALL`/`MUST` and `Purpose` length checks).
   - Non-structural headings (OpenSpec extra H2s; SpecKit plain headings & non-structural H2/H3s) accept `{#id kind=... key="..." label="..."}` via `vibe-specdoc`'s `md_attrs`.
4. **Unified Document-Wide XML ID Namespace & Closed 38-Code Diagnostics (`H6`, `H8`, `M3`):**
   - `vibe-dialect` validates one unified ID namespace per lowered document across `doc.id`, all `Section.id`s, all `Fact.id`s (counting `@fact/code:ID` + bound `Fence.fact` once), and OpenSpec archive tombstones (`archive.rs` checks live section AND live fact IDs).
   - Collisions emit `duplicate-key` (`Severity::Error`) naming the colliding ID and its first physical line, and demote the duplicate ID in-memory so `from_xml(to_xml(&doc)) == Ok(doc)` ALWAYS holds!
   - Malformed Vibe directives use existing closed-list codes (`invalid-key`, `duplicate-key`, `unsupported-construct`), keeping the 38-code closed list unchanged.
   - OpenSpec archive tombstones remain requirement-level (`PROP-082#TOMBSTONES-FROM-ARCHIVE`) with explicit live-fact collision refusal (no fabricated child-fact tombstones from name-only removals: `H8`).
5. **Checkout-Authorized Downstream Consumers (`H9`, `M1`, `M2`, Scout 2 §2–§4):**
   - `LOWERED.toml` schema 1 remains section-only (`LoweredDocument.units`), while `LoweredDocument.fact_origins: Vec<FactOrigin>` provides in-memory physical fact line ranges.
   - `vibe-facts` (`observe_authored_source_anchored`, `sync::check_with_target` / `reconcile_with_target`), `FactsSyncCheck::run_with_target`, and `vibe facts` CLI (`TargetPairArgs` + `stealth_select`) resolve dialect facts from anchored authored capture and NEVER delete host `origin="spec"` registry records when a target checkout is unselected or unavailable.
   - `vibe where spec://<coord>/<mount>/<doc>#<ANCHOR>` resolves both section and fact anchors to the editable Markdown file + physical line range across Normal, Isolated Stealth, and Overlay Stealth checkouts.
   - `vibe coverage` (`vibe-requirements/src/sources.rs` + `vibe-trace`) threads `bound_target` so Overlay Stealth dialect units and target-checkout `specmark` code edges join cleanly (keeping `coverage` requirement denominator strictly `kind=req` baseline sections per `PROP-087`).
