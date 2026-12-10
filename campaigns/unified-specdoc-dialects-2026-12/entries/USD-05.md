# Entry USD-05 — Universal Spec Annotation Skill Package (`org.vibevm.world/spec-annotate@1.0.15` / `vibe-annotate-specs`)

**Wave:** 1b (branch `usd/USD-05`, `vibevm-builder-9`, parallel with `USD-01`)
**Depends on:** Gate F Rev 2 commit on `main` (100% disjoint from `USD-01`..`USD-04`!)
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-081#SPEC-ANNOTATE-SKILL`

## Allowed Write Area (Strictly Disjoint From `USD-01`..`USD-04`!)
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/vibe.toml` *(new)*
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/LICENSE.md` *(new — UPL-1.0 matching `vibevm/vibepacks/org.vibevm.world/addressable-specs/v1.0.13/LICENSE.md`)*
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/README.md` *(new)*
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/vibevm/vibespecs/boot/16-flow-spec-annotate.md` *(new concise boot snippet)*
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/SKILL.md` *(new)*
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/semantic-decomposition.md` *(new)*
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/native-markdown.md` *(new)*
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/openspec-2-2.md` *(new)*
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/speckit-1-4.md` *(new)*
- `crates/vibe-cli/tests/cli_spec_annotate_skill.rs` *(new integration test suite)*

**FORBIDDEN:** `vibevm/vibepacks/org.vibevm.sdd/**` (frozen `1.0.15` inventory in `trinity_w0b_packs.rs`!), `crates/vibe-specdoc/**`, `crates/vibe-dialect/**`, `crates/vibe-facts/**`, `crates/vibe-check/**`, `crates/vibe-workspace/**`, `crates/vibe-requirements/**`, `crates/vibe-trace/**`.

## Required Deliverables
1. **Valid `org.vibevm.world/spec-annotate` (`1.0.15`) Flow Package:**
   - `kind = "flow"`, `epoch = 1`, `format = "normal"`, `license = "UPL-1.0"`, `authors = ["Oleg Chirukhin"]`, `[compatibility] min_vibe_version = "1.0.15"`.
   - Declares `[boot_snippet]` (`vibevm/vibespecs/boot/16-flow-spec-annotate.md`, `category = "flow"`) and `[[skill]] name = "vibe-annotate-specs"`, `path = "skills/vibe-annotate-specs"`, `include = ["SKILL.md", "references/*.md"]`.
   - Every relative link inside `SKILL.md` resolves within `skills/vibe-annotate-specs/references/` (no broken links, no outward cross-skill links).
2. **Actionable, High-Signal `vibe-annotate-specs` Skill & Reference Guides:**
   - **Core workflow (`SKILL.md`):**
     1. **Detect format & stealth topology** (Normal, Isolated Stealth `<vibe_dir>`, Overlay Stealth `<source_dir>`): determine whether target files are Native VibeVM Markdown (`vibevm/vibespecs/**/*.md`), OpenSpec 2.2 (`openspec/specs/**`, `openspec/changes/**`), or SpecKit 1.4 (`specs/**`, `.specify/memory/constitution.md`) — NEVER convert an OpenSpec/SpecKit file into XML or relocate files across stealth boundaries.
     2. **Code linkage is optional (default OFF unless requested):** focus purely on specification structure, semantic decomposition, stable anchors, and honest spec-stage lifecycle markers (`@spec/plan`, `@spec/work`, `@spec/done` — NEVER invent `@impl/done` or `@test/done` without verified code/test evidence!).
     3. **Heading & Section Enrichment:**
        - Native Markdown: `# Title {#root}` and `## Heading {#ID kind=req|prop|design|principle|scenario|guide key="..." label="area:topic"}`, plus section `@status:...` and `@relates:<verb> spec://...#...`.
        - OpenSpec 2.2 (`references/openspec-2-2.md`): **NEVER put `{#...}` on `### Requirement: <Name>` or `#### Scenario: <Name>`** (keeps upstream OpenSpec & delta patcher 100% compatible!); put `{#ID kind=... label="..."}` ONLY on extra non-structural H2 sections; place `@status:<stage>/<state>` and `@relates:<verb> spec://...#...` on leading lines right below `## Purpose`, `### Requirement:`, or `#### Scenario:` headers; preserve RFC-2119 `SHALL`/`MUST` and `Purpose >= 50` prose characters outside metadata lines.
        - SpecKit 1.4 (`references/speckit-1-4.md`): keep `### User Story N - ... (Priority: Pn)`, `- **FR-001**:`, `- **SC-001**:`, `## Core Principles` structural forms intact; add `{#ID kind=... key="..." label="..."}` on all non-structural H2–H6 headings (`spec.md`, `constitution.md`, `plan.md`, `data-model.md`, `research.md`, `quickstart.md`, `contracts/*.md`); add `@status:` / `@relates:` in section and `FR-NNN` preambles; indent code-fact examples by 2+ spaces inside `FR-NNN` continuations.
     4. **Semantic Fact Decomposition (`references/semantic-decomposition.md`):**
        - *One Fact = One Verifiable Decision/Invariant*: how to split multi-claim paragraphs into separate blank-line-delimited `@fact:ID` paragraphs (avoiding swallowed definitions!), `- @fact:ID` bullet/task lists, table-cell `@fact:ID` matrices, and `@fact/code:ID ... @spec/done` + adjacent fenced code blocks for normative wire/CLI/config examples.
        - *Stable Domain Naming (`[A-Za-z][A-Za-z0-9_-]*`)*: semantic `UPPER-KEBAB-CASE` IDs (`AUTH-TOKEN-TTL`, `CACHE-EVICT-LRU`), NEVER positional `FACT-1`/`REQ-2`; document-wide single-namespace uniqueness check (no collision with requirement/scenario/FR/principle/tombstone IDs!).
        - Concrete Before → After examples in each reference guide (`native-markdown.md`, `openspec-2-2.md`, `speckit-1-4.md`).
     5. **Mandatory Mechanical Verification Step:**
        - Run `vibe dialect check` (for OpenSpec/SpecKit) or `vibe spec fmt --check` (for Native Markdown), then `vibe install --offline` (where mirrors apply) and `vibe check`, fixing any `invalid-key`, `duplicate-key`, or `unsupported-construct` diagnostic before finishing.
3. **Integration Test (`crates/vibe-cli/tests/cli_spec_annotate_skill.rs`):**
   - Verifies `vibe check` on `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15` passes with 0 errors.
   - Installs `"flow:org.vibevm.world/spec-annotate" = "=1.0.15"` into a scratch consumer project (`--offline --registry <repo>/vibevm/vibepacks`), verifies `.agents/skills/vibe-annotate-specs/SKILL.md` and all 4 `references/*.md` files are projected, every relative markdown link in `SKILL.md` resolves on disk, and existing `trinity_w0b_packs` stays green!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` on `crates/vibe-cli/tests/cli_spec_annotate_skill.rs`; `< 600` physical lines.
2. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_spec_annotate_skill --test trinity_w0b_packs`
3. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
4. Clean commit on `usd/USD-05` (zero AI attribution, NO `git push`).
