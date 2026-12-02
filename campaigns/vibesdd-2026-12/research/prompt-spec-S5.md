##subagent-quiet-clause

ROLE: specification author (Stage D — `S5: VSDD-SPECDOC5`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`; read it first and follow every rule literally.

Read:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (§1, §6, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-SPECDOC5`)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-084-process-status.xml` (style model)
- `/home/olegchir/vibevm-sdd-plan/vibesdd/audit/scout-core.json` (item `specdoc4-vs-specdoc5-markdown`)

Write (ONLY these three files under `/data/git/vibevm`, NEVER in your older worktree):
1. `/data/git/vibevm/vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml` (NEW) — normative facts for:
   - `CONVERTER_RECIPE = "specdoc/5"`;
   - Exact heading attribute grammar `{#ID kind=<kind> key="<escaped>" label="<ns:val>" ...}` (preserving plain `{#ID}` byte-for-byte, supporting unkinded keyed tombstones, internal spaces & escaped quotes in `key`, repeated `label`);
   - Exact `@status:stage/state` (and optional `ref="spec://..."` for void tombstones) + ordered `@relates:<verb> <spec://uri#frag>` lines (NO HTML comments);
   - Exact `unit_digest` bit-for-bit parity between `specdoc/5` Markdown and `specdoc/4` XML;
   - Lossless `XML ↔ Markdown` conversion in `convert_xml` / `classify_projection` (`ByteStable` / zero attribute loss);
   - `vibe-facts` and `vibe-check` (`unit_model`, `unit_links`) full parity for native `specdoc/5` Markdown specs;
   - `vibe-workspace` slot materialization into Markdown targets + `vibe-requirements` native fold on Markdown baselines (applying XML op payloads into `Section` pivot and emitting canonical `specdoc/5` Markdown with byte-stability verification).
2. `/data/git/vibevm/vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` (IN-PLACE AMENDMENT) — update `#MARKDOWN-FORM-UNSUPPORTED` and `#KINDED-SECTIONS-READ-XML-DIRECTLY` in place to point cleanly to `PROP-090` (`specdoc/5` native Markdown support), flipping only those changed facts to `status="spec/done"` and preserving all other `impl/done` facts verbatim!
3. `/data/git/vibevm/vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` (IN-PLACE AMENDMENT) — update `#MARKDOWN-TARGET-REFUSES` in place to allow lossless `specdoc/5` Markdown targets per `PROP-090` while continuing to refuse genuinely unrepresentable constructs; flip only that fact to `status="spec/done"` and preserve all other `impl/done` facts verbatim!

Validate all three files with `python3` (`xml.etree.ElementTree.parse` + unique fact IDs). Do NOT run git write commands or cargo builds.
Finish with `worker_done` (at most 12 lines): paths; fact counts and IDs per file; any decisions added beyond `DESIGN.md`; any new error codes.
Placement: this machine (local), the user named it.
