##subagent-quiet-clause

ROLE: decomposer (Stage E — Milestone `VSDD-INSPECTORS`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECOMPOSER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-INSPECTORS-*.md` and `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-INSPECTORS.entries.json`.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT edit Rust code, Cargo files, PROPs, or `plan.toml`. Do NOT run cargo or git write commands. Do NOT spawn subagents. Do NOT read `PROP-055`.

Milestone: `VSDD-INSPECTORS`
Capabilities (size your entries <= 500 changed lines, 1 observable behaviour; note entry-level dep on `VSDD-FOUNDATION-PREP` for shared CLI/MCP files and `VSDD-SPECDOC5-READERS` for final XML+MD host-map parity if needed):
- `VSDD-INSPECTORS-TOMBSTONE-CODE`: Add optional `tombstone: { heir? }` on `SpecUnit` + optional `edge_context: { symbol, uri, heir? }` on `Warning` in canonical `core-ai-native/v1.0.13/schemas/specmap.jtd.json` + regenerate via `xtask codegen` (note `tools/jtd-codegen/jtd-codegen` prerequisite!) AND sync into host-compiled `rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap` (`F0-004`), populate from XML/MD void tombstones, emit `code-edge-to-tombstone` without redirecting, surface in `vibe-check` via acyclic provider (`F0-002`).
- `VSDD-INSPECTORS-S2-TREE`: Preserve `package-tree.schema.v1.json` strictly untouched (`F0-006`); add `v2` schema (`--schema-version 2`) on `Boot` + `StaticContribution` (`content_sha256`, `hash12`, `renamed_anchors` storing full `{ old_uri, heir_uri, document }` successor rows sorted deterministically per `F0-034`).
- `VSDD-INSPECTORS-S1-WHERE`: Acyclic `CodePositionProvider` trait in `vibe-workspace/src/where_ctx/` implemented by `vibe-trace` (`F0-002`), `vibe where "<phrase>"` and `vibe where <path:line>` (`vibe-where-report/1` with `hits`, `state`, `truncated`, `total_matching` before `--limit` per `F0-034`), CLI + MCP `where_context`.
- `VSDD-INSPECTORS-S3-COMPAT`: `crates/vibe-publish/src/compat.rs` public anchor inventory (`live(kind)|void(optional heir)|absent`), full transition table (`removed-without-tombstone`, `kind-changed`, `removed-with-tombstone`, `added`), offline/local `vibe registry check-compat [--against <PREV>]` (`vibe-anchor-compat/1`, exit 1 on errors), and `vibe-publish/src/orchestrator.rs` pre-publish gate (`--allow-breaking-anchors`, nonblocking first release vs inaccessible explicit baseline refusal per `F0-013`/`F0-025`).
- `VSDD-INSPECTORS-HELP`: Categorized `vibe --help` with 6-question quick-guide header block (`change review`, `where`, `coverage`, `process status`, `units`, `tree`) and clean Clap `help_heading` groups on all `Command` variants without breaking any command name or alias (`F0-024`; depends on all command-adding capabilities `VSDD-FOUNDATION-SPEC-NEW`, `VSDD-PROCESS-BOOTSTRAP`, `VSDD-INSPECTORS-S1-WHERE`, `VSDD-REVIEW-COVERAGE-S4` so snapshot sees final commands!).

Normative text (read all of it; PROP wins over DESIGN where more precise):
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`

Read also:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §5, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-INSPECTORS`)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- Two format models: `/data/git/vibevm/campaigns/polyglot-platform-2026-11/entries/POLY-COEXIST-LOST-BLOCK-1.md` and `/data/git/vibevm/campaigns/advanced-architecture-2026-11/entries/ADV-SDD-CHANGE-READ-1.md`
- The exact Rust files under `/data/git/vibevm/crates/` and `vibevm/vibepacks/org.vibevm.ai-native/` your entries touch (verify `wc -l`, signatures, JTD schemas, struct literals, exhaustive matches!).

Save as you go: write each `VSDD-INSPECTORS-*.md` file immediately and rewrite `research/VSDD-INSPECTORS.entries.json` after every entry!
Finish with `worker_done` (at most 20 lines): entries per capability; every decision added; questions for lead with default used; any code fact contradicting DESIGN/PROP.
Placement: this machine (local), the user named it.
