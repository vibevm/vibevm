##subagent-quiet-clause

ROLE: specification author (Stage D — `S4: VSDD-INSPECTORS & VSDD-DOCS-EVALS`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`; read it first and follow every rule literally.

Read:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (§1, §5, §7, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-INSPECTORS`, `VSDD-DOCS-EVALS`)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-084-process-status.xml` (style model)
- `/home/olegchir/vibevm-sdd-plan/vibesdd/audit/scout-core.json` & `scout-ecosystem.json`

Write (ONLY these three files under `/data/git/vibevm`, NEVER in your older worktree):
1. `/data/git/vibevm/vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml` (NEW) — normative facts for:
   - Code-edge tombstone reporting (`code-edge-to-tombstone` in `core-ai-native-specmap` + `vibe check`, reporting `(file, line, symbol, uri, heir)` without silently redirecting);
   - `S-2` completion in `vibe tree --json` (`content_sha256`, `hash12`, `renamed_anchors`, backward compatible with `package-tree.schema.v1`);
   - `S-1` reverse context inspector (`vibe where "<phrase>"` / `vibe where <path:line>` + MCP `where_context`, `vibe-where-report/1`, reporting all ambiguous owners & editable source paths);
   - `S-3` pre-publish anchor compatibility (`vibe registry check-compat --against <PREV>` + `vibe-publish` pre-gate flagging `removed-without-tombstone` and `kind-changed`, `--allow-breaking-anchors` explicit override);
   - Categorized 6-question `vibe --help` (`help_heading` groups with Everyday SDD & Inspection first, zero broken command names/aliases).
2. `/data/git/vibevm/vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml` (IN-PLACE CHECK/AMENDMENT) — verify `#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED` explicitly covers code-edge `code-edge-to-tombstone` reporting and cross-references `PROP-089` cleanly; preserve all `impl/done` facts verbatim!
3. `/data/git/vibevm/vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml` (NEW) — normative facts for:
   - Executable "First Hour on VibeSDD" tutorial page in `org.vibevm.core/vibevm-docs` verified by `vibe doc check --examples` with nonzero matched denominator (`>= 8`, 0 skipped/differ/failed) and isolated `<example id="..." fixture="...">` sandboxes;
   - Deterministic 12-case + blind-reviewer eval corpus (`B vs C` identical-binary ablation, blind-reviewer XML vs Markdown review view, brownfield bug-vs-promise, 2-branch Git merge replay);
   - Ten campaign acceptance trials in `crates/vibe-cli/tests/trial_vibesdd.rs`.

Validate all three files with `python3` (`xml.etree.ElementTree.parse` + unique fact IDs). Do NOT run git write commands or cargo builds.
Finish with `worker_done` (at most 12 lines): paths; fact counts and IDs per file; any decisions added beyond `DESIGN.md`; any new error codes.
Placement: this machine (local), the user named it.
