##subagent-quiet-clause

ROLE: Stage F0 Spec Reconciler — Batch 3 (`PROP-089`, `PROP-090`, `PROP-092`, `PROP-078`, `PROP-079`).

STRICT LOCKS:
1. Edit ONLY these 5 files under `/data/git/vibevm/vibevm/vibespecs/common/` (NEVER touch your older worktree, Rust code, or other PROPs):
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`
2. Do NOT run git write commands or cargo builds. Do NOT spawn subagents. Do NOT read `PROP-055`.

Read:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §11.2 F0-reconciled contracts!)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SYSTEM-SKEPTIC.md` (your assigned items below)
- The 5 PROP files listed above.

Apply ALL of these exact F0 reconciliations IN PLACE across your 5 files (preserving untouched `impl/done` facts verbatim):
- **F0-001 (`PROP-090#LABEL-REPEATABLE`, `#SECTION-LABEL-LIST`, `PROP-078#SECTION-ATTRIBUTES-XML`, `#SECTION-ATTRIBUTE-ORDER`, `#UNIT-DIGEST`):** XML encodes `Section.label: Vec<String>` in **ONE** `label="..."` attribute with space-separated tokens (valid XML 1.0, order & duplicates preserved, 0/1-label bytes & `unit_digest` byte-identical to today); Markdown `specdoc/5` keeps repeatable `label="..."`; `units-report` emits first label or null.
- **F0-004 & F0-012 (`PROP-089#CODE-EDGE-*`, `PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED`, `PROP-090#READER-PARITY`, `PROP-078#ENGINE-TOLERANCE`):** `specmap.jtd.json` adds optional `tombstone: { heir?: string }` on `SpecUnit` (present even for void-without-heir!) and optional `edge_context: { symbol, uri, heir? }` on `Warning`, regenerated canonically AND synced into host-compiled `rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap`; update `core-ai-native-specmap/src/mdspec/lines.rs` to parse `specdoc/5` `{#ID ...}` headings so XML and MD yield identical URIs and tombstones in host `specmap`.
- **F0-006 & F0-034 (`PROP-089#TREE-*`, `#WHERE-*`):** Keep `package-tree.schema.v1.json` strictly untouched; emit enriched `content_sha256`/`hash12` + `renamed_anchors` (full `{ old_uri, heir_uri, document }` successor table covering both renames and removals with heirs) under `v2` (`--schema-version 2`, Rust type `Boot`); for `where`, define deterministic ordering, `hits`, `state`, `truncated` + `total_matching` before `--limit` (so `--limit 1` never hides ambiguity!), limit bounds, and unknown-source nullability; use acyclic `CodePositionProvider` (`F0-002`).
- **F0-013 & F0-025 (`PROP-089#COMPAT-*`, `#INSPECTORS-ARE-READ-ONLY`):** Define public anchor inventory keyed by versionless `document#anchor` with state `live(kind) | void(optional heir) | absent`, full transition table (including void-without-heir and first-release publish nonblocking vs missing-explicit-baseline refusal); make compat exit-1-with-report exception explicit, bracket `[--against <PREV>]`, and keep standalone check-compat offline/local-only.
- **F0-024 (`PROP-089#HELP-HEADING-GROUPS`):** Keep nested `vibe change review` (`diff` alias); put the 6-question quick-guide block at the top of `vibe --help` and group actual top-level `Command` variants under Clap `help_heading` categories (no nonexistent top-level `review` command).
- **F0-020, F0-021, F0-022 (`PROP-090`, `PROP-078#ABSENT-ATTRIBUTES-COMPATIBLE`, `#UNIT-MODEL-CHECK`):** Specify reversible backslash escaping for ordinary body lines starting with `@status:`, `@relates:`, or `\@` (fenced blocks literal) so `XML → MD → XML` is truly lossless; reconcile `OLD-MARKDOWN-RESPELLED` vs unchanged-heading guarantee cleanly; update `PROP-078#UNIT-MODEL-CHECK` to cover both `.xml` and `.md`.
- **F0-031, F0-036, F0-037 (`PROP-092`):** Trial 1 explicitly runs `vibe spec new` after `init --from-flow`; Trial 5 includes an unrelated stale pin; permit seeded *inputs* while real binaries produce all tested behavior; freeze the 12 named eval case IDs & blind presentation-order randomization; align docs lesson path to `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibevm/vibespecs/start/vibesdd-first-hour.xml` and note `vibe 1.0.14` floor alignment cleanly.

Validate all 5 files with `python3` (`xml.etree.ElementTree.parse` + unique fact IDs). Finish with `worker_done` (at most 12 lines): exact facts updated per file and F0 IDs resolved.
Placement: this machine (local), the user named it.
