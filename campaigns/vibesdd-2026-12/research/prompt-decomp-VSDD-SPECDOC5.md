##subagent-quiet-clause

ROLE: decomposer (Stage E — Milestone `VSDD-SPECDOC5`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECOMPOSER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-SPECDOC5-*.md` and `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-SPECDOC5.entries.json`.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT edit Rust code, Cargo files, PROPs, or `plan.toml`. Do NOT run cargo or git write commands. Do NOT spawn subagents. Do NOT read `PROP-055`.

Milestone: `VSDD-SPECDOC5`
Capabilities (size your entries <= 500 changed lines, 1 observable behaviour):
- `VSDD-SPECDOC5-GRAMMAR`: `Section.label: Vec<String>` (ONE space-separated XML `label="..."` attribute preserving 0/1-label bytes & `unit_digest` per `F0-001`), `CONVERTER_RECIPE = "specdoc/5"`, `crates/vibe-specdoc/src/md_attrs.rs` (split `md_in.rs` cleanly under 600 lines per `F0-026`), heading `{#ID kind=... key="..." label="..."}`, `@status:stage/state[ ref="..."]`, ordered `@relates:<verb> <uri>`, reversible `\`-escaping for ordinary body lines starting with `@status:`/`@relates:`/`\@` (`F0-020`), exact `unit_digest` parity.
- `VSDD-SPECDOC5-CONVERSION`: Lossless `XML ↔ Markdown` in `convert_xml` / `classify_projection` (`ByteStable` / zero attribute loss), updating `xml_relates_tests.rs` & conversion fixtures cleanly.
- `VSDD-SPECDOC5-READERS`: `vibe-facts` (`units.rs`, `report.rs`) & `vibe-check` (`unit_model.rs`, `unit_links.rs`, min-vibe-version check) reading kinded units & relations from BOTH `.xml` and `specdoc/5` `.md` + updating `core-ai-native-specmap/src/mdspec/lines.rs` (and vendored `rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec/lines.rs` per `F0-012`!) to parse `specdoc/5` `{#ID ...}` headings identically to XML.
- `VSDD-SPECDOC5-SLOTS-FOLD`: `vibe-workspace` (`vibedeps/derived/dialect.rs`, `a3_tests.rs`) lifting `MARKDOWN-TARGET-REFUSES` for lossless `specdoc/5` slots (keeping lowered `.xml` tree + updating `LOWERED.toml` `specdoc/5`), and `vibe-requirements` native `fold` applying XML op payloads cleanly to `specdoc/5` Markdown baseline files with byte-stability verification.

Normative text (read all of it; PROP wins over DESIGN where more precise):
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

Read also:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §6, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-SPECDOC5`)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- Two format models: `/data/git/vibevm/campaigns/polyglot-platform-2026-11/entries/POLY-COEXIST-LOST-BLOCK-1.md` and `/data/git/vibevm/campaigns/advanced-architecture-2026-11/entries/ADV-SDD-CHANGE-READ-1.md`
- The exact Rust files under `/data/git/vibevm/crates/` and `vibevm/vibepacks/org.vibevm.ai-native/` your entries touch (verify `wc -l`, signatures, struct literals, exhaustive matches!).

Save as you go: write each `VSDD-SPECDOC5-*.md` file immediately and rewrite `research/VSDD-SPECDOC5.entries.json` after every entry!
Finish with `worker_done` (at most 20 lines): entries per capability; every decision added; questions for lead with default used; any code fact contradicting DESIGN/PROP.
Placement: this machine (local), the user named it.
