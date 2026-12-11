##subagent-quiet-clause

# Worker Brief — Wave 1b (`USD-05`): Universal Spec Annotation Skill Package (`org.vibevm.world/spec-annotate@1.0.15` / `vibe-annotate-specs`)

**Role:** Mode 3 Implementer for `USD-05` (`unified-specdoc-dialects-2026-12`, parallel with `USD-01`)
**Pinned Base Revision:** `75dd084a8f90dc649fd6e77ba915a8c87e774599` (already checked out on branch `usd/USD-05` in `vibevm-builder-9`)
**Target Branch:** `usd/USD-05` (commit locally on `usd/USD-05`; do NOT `git push`)
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-081#SPEC-ANNOTATE-SKILL`

## Mandatory Reading (Read ONLY These Docs + Reference Packages)
1. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/entries/USD-05.md`
3. Reference package examples (read-only, to match exact VibeVM `flow` package, `[[skill]]`, license, and test idioms):
   - `vibevm/vibepacks/org.vibevm.world/addressable-specs/v1.0.13/{vibe.toml,LICENSE.md,README.md}`
   - `vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.15/vibe.toml`
   - `crates/vibe-cli/tests/trinity_w0b_packs.rs` (lines 1-130 & 1965-2030, read-only)

Do NOT read `vibevm/vibespecs/boot/**` (the 145k boot lane).

## Standing Rules
- **Zero AI attribution:** No `Co-authored-by` or AI credit anywhere. Use Conventional Commits (e.g. `feat(packs): add org.vibevm.world/spec-annotate v1.0.15 skill package`).
- **No `git push`:** Commit cleanly on `usd/USD-05` only.
- **Strict `< 600` physical lines** on `crates/vibe-cli/tests/cli_spec_annotate_skill.rs`; zero `unsafe`; keep `cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `cargo xtask conform check` (`0 new`).
- **Environment:** Use `TMPDIR=/tmp` and your worktree's own default `target/` directory (do NOT point `CARGO_TARGET_DIR` at `/data/git/vibevm/target`, because `USD-01` is building in parallel!).

## Authorized Write Area (STRICTLY DISJOINT FROM `USD-01`..`USD-04`)
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/vibe.toml`
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/LICENSE.md`
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/README.md`
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/vibevm/vibespecs/boot/16-flow-spec-annotate.md`
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/SKILL.md`
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/semantic-decomposition.md`
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/native-markdown.md`
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/openspec-2-2.md`
- `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15/skills/vibe-annotate-specs/references/speckit-1-4.md`
- `crates/vibe-cli/tests/cli_spec_annotate_skill.rs`

**FORBIDDEN:** `vibevm/vibepacks/org.vibevm.sdd/**`, `crates/vibe-specdoc/**`, `crates/vibe-dialect/**`, `crates/vibe-facts/**`, `crates/vibe-check/**`, `crates/vibe-workspace/**`, `crates/vibe-requirements/**`, `crates/vibe-trace/**`.

## Critical Implementation Checkpoints
1. **Craft an Exceptionally Clear, Practical, Self-Contained Skill (`vibe-annotate-specs`):**
   - A fresh cold agent reading `SKILL.md` + the matching `references/*.md` MUST immediately know how to take an unannotated specification and turn it into an idiomatic, multi-fact VibeVM specification **without needing code linkage** (`specmark` optional/off unless explicitly asked):
     - **Step 1 — Detect Topology & Format:** Normal vs Isolated Stealth (`<vibe_dir>`) vs Overlay Stealth (`<source_dir>`); Native Markdown (`vibevm/vibespecs/**/*.md`) vs OpenSpec 2.2 (`openspec/specs/**`, `openspec/changes/**`) vs SpecKit 1.4 (`specs/**`, `.specify/memory/constitution.md`). Never convert OpenSpec/SpecKit to XML or move files across stealth boundaries.
     - **Step 2 — Semantic Decomposition (`references/semantic-decomposition.md`):**
       - *One Fact = One Checkable Claim / Decision*: break multi-sentence monolithic prose into distinct blank-line-separated `@fact:ID` paragraphs (explain why two consecutive lines without a blank line trigger a swallowed-definition error!), `- @fact:ID` lists / `- [ ] @fact:ID` task lists, table-cell `@fact:ID` matrices, and `@fact/code:ID ... @spec/done` immediately above fenced normative code/wire/config examples.
       - *Stable Domain IDs (`[A-Za-z][A-Za-z0-9_-]*`)*: semantic `UPPER-KEBAB-CASE` names (`SESSION-IDLE-TIMEOUT`, `CACHE-EVICT-LRU`), never positional `FACT-1`/`ITEM-2`; single document-wide ID namespace (never collide with title, section, requirement, scenario, `FR-NNN`, `USN`, or archived tombstone IDs!).
       - *Honest Lifecycle Statuses*: use `@spec/plan`, `@spec/work`, or `@spec/done` based on specification maturity; **NEVER fabricate `@impl/done` or `@test/done`** unless code & tests were actually verified!
     - **Step 3 — Format-Specific Rules & Concrete Before/After Examples:**
       - `native-markdown.md`: `# Title {#root}`, nested `## Heading {#ID kind=req|prop|design|principle|scenario|guide key="..." label="area:topic"}`, leading `@status:<stage>/<state>` & `@relates:<verb> spec://...#...`.
       - `openspec-2-2.md`: **NEVER put `{#...}` on `### Requirement: <Name>` or `#### Scenario: <Name>`** (preserves upstream OpenSpec CLI & delta patcher!); `{#ID kind=... label="..."}` ONLY on extra non-structural H2 sections; `@status:` and `@relates:` on leading lines right under `## Purpose`, `### Requirement:`, or `#### Scenario:`; preserve `SHALL`/`MUST` and `Purpose >= 50` prose chars outside metadata lines.
       - `speckit-1-4.md`: keep `### User Story N - ... (Priority: Pn)`, `- **FR-001**:`, `- **SC-001**:`, `## Core Principles` intact; put `{#ID kind=... key="..." label="..."}` on all non-structural H2–H6 headings (`spec.md`, `constitution.md`, `plan.md`, `data-model.md`, `contracts/*.md`); put `@status:` / `@relates:` in section and `FR-NNN` preambles; indent `@fact/code:ID` and its fenced code block by 2+ spaces inside `FR-NNN` continuations.
     - **Step 4 — Mechanical Verification:** `vibe dialect check` (OpenSpec/SpecKit) or `vibe spec fmt --check` (Native Markdown), `vibe install --offline`, and `vibe check` (`0` errors!).
2. **Package Hygiene & Integration Test (`cli_spec_annotate_skill.rs`):**
   - Note that the boot snippet `vibevm/vibespecs/boot/16-flow-spec-annotate.md` inside `spec-annotate/v1.0.15/` is itself a VibeVM spec file checked by `vibe check` — give it a valid `# ... {#root}` heading and `@fact:... @impl/done` (or clean valid specdoc Markdown) so `vibe check` on the package root reports **0 errors**!
   - In `cli_spec_annotate_skill.rs`: verify `vibe check` on `vibevm/vibepacks/org.vibevm.world/spec-annotate/v1.0.15` passes with 0 errors, install `"flow:org.vibevm.world/spec-annotate" = "=1.0.15"` offline from `<repo>/vibevm/vibepacks` into a scratch project, verify `.agents/skills/vibe-annotate-specs/SKILL.md` and all 4 `references/*.md` files project cleanly, and verify every relative markdown link in `SKILL.md` exists on disk.

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` on `crates/vibe-cli/tests/cli_spec_annotate_skill.rs` (`< 600` physical lines).
2. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_spec_annotate_skill --test trinity_w0b_packs`
3. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
4. Clean commit on `usd/USD-05` (no `git push`).

Report commit SHA, branch, physical line counts, and test verdicts.
