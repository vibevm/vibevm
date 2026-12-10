##subagent-quiet-clause

# Mode 1 Cold Skeptic Brief — Adversarial Design & Edge-Case Audit for Unified Vibe SpecDoc in OpenSpec & SpecKit

**Role:** Mode 1 Cold Skeptic (`unified-specdoc-dialects-2026-12`)
**Pinned Base Revision:** `3c3fa7e559e5728e1fecd785eccb2898359d19cc`
**Output Report Path (ONLY file you may write):** `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/audit/raw/cold-skeptic.md`

## Rules
- **Do NOT read** `vibevm/vibespecs/boot/**` (the 145k boot lane).
- **Read-only adversarial audit:** Do NOT edit any product file, do NOT run `cargo build` or `cargo test`, and do NOT create any git commit.
- Read `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/VISION.md`, then inspect the pinned Rust implementation across `crates/vibe-dialect/**`, `crates/vibe-specdoc/**`, `crates/progress-core/**`, `crates/vibe-facts/**`, `crates/vibe-requirements/**`, `crates/vibe-check/**`, `crates/vibe-workspace/**`, and `vibevm/vibespecs/common/{PROP-045*,PROP-078*,PROP-079*,PROP-080*,PROP-081*,PROP-082*,PROP-083*}`.

## Adversarial Risk Axes to Attack (Severity-Rank Every Finding: Critical / High / Medium / Low, With Exact File:Line Citations, Required Contract Invariant, and Mode 3 Behavioral Witness)
1. **Vanilla Markdown Breakage & Subtle Grammar Collisions (`progress-core` vs CommonMark):**
   - What vanilla Markdown patterns legitimately appear in real-world OpenSpec / SpecKit files that `progress-core::parse_document` / `vibe-specdoc::from_markdown` might REJECT as syntax errors or misinterpret? (Check: `##` inside paragraphs or list items, `@` mentions like `@alice` or `@fission-ai/openspec` or `@param` JSDoc or `@status` in prose/code, `{#...}` in prose/JSON examples, nested lists vs flat-list lowering in `md_in.rs`, GFM task boxes `- [ ]` in `tasks.md` vs `spec.md`, tables with alignment colons, HTML blocks/comments `<!-- ... -->`, thematic breaks `---`, YAML frontmatter, CRLF line endings, deep blockquotes!)
2. **Anchor & Fact ID Collisions Within a Lowered Document:**
   - OpenSpec synthesizes slugified IDs from `### Requirement: <Title>` and `#### Scenario: <Title>` (PROP-079 title codec); SpecKit synthesizes IDs from `FR-001`, headings, etc. What happens if an authored `{#ID}` or `@fact:ID` / `##ID` collides with a synthesized requirement/scenario/FR ID, or with a tombstone ID from `openspec/changes/archive/`, or duplicates across two requirements in the same capability spec?
3. **OpenSpec `pin` / `apply` / `close` Text Patcher & Digest Drift (`openspec/patch.rs` + `PATCH-POST-VERIFY`):**
   - Attack every interaction between Vibe directives (`{#ID}`, `@fact:ID`, `@status:impl/done`, `@fact/code:ID`, `relates`) and OpenSpec delta operations (`ADDED`, `MODIFIED`, `REMOVED`, `RENAMED`):
     - If a baseline requirement has `@fact:TOKEN-TTL ... @status:impl/done` and a `MODIFIED` delta updates it (or vice versa), how do `unit_digest`, `pins.toml`, `openspec/patch.rs` byte-slicing, and `PATCH-POST-VERIFY` behave?
     - What if `{#CUSTOM-ID}` is written on `### Requirement: Session {#CUSTOM-ID}` — does it break `MODIFIED` / `REMOVED` / `RENAMED` name matching or upstream OpenSpec CLI compatibility? What is the exact safe rule?
     - What if a requirement containing child `@fact:X` is `REMOVED` and archived — what tombstones (`PROP-082#TOMBSTONES-FROM-ARCHIVE`) must be emitted so deleted fact IDs cannot silently vanish or collide?
4. **Line-Number Offset, `LOWERED.toml` Origin Table & Stealth / Multi-Worktree Paths:**
   - When `vibe-dialect` slices a requirement body starting at line `L` and feeds it to `vibe-specdoc` / `progress-core`, off-by-one errors in line offsets or CRLF normalization will corrupt diagnostic line numbers and `LOWERED.toml` origin ranges (`vibe where` in Normal, Isolated Stealth, and Overlay Stealth `.vibe/mirrors/<checkout-key>/<mount>`). Verify the exact coordinate math!
5. **Security / Resource Bounds & Closed Diagnostic Code List (`PROP-081`):**
   - Check pathological inputs (deeply nested quotes/lists, huge fact counts, malformed UTF-8/attributes) and verify `PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST` compatibility (if a new diagnostic code is added vs reusing existing closed-list codes, check every exhaustive match and closed-list test in the workspace!).
6. **Downstream Surprises (`vibe-facts`, `FactsSyncCheck`, `vibe coverage`, `specmap`):**
   - Check whether minting real `Fact`s with `@status:impl/done` or `@status:spec/plan` in lowered mirrors causes `FactsSyncCheck` (`vibe check`) to suddenly FAIL on projects that do (or don't) have `vibefacts`, or causes `vibe facts sync --write` to try writing/scanning generated mirror paths or missing Overlay Stealth target paths!

Write the complete severity-ranked report to `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/audit/raw/cold-skeptic.md` and report completion.
