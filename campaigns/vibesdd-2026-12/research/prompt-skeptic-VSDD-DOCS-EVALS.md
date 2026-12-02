##subagent-quiet-clause

ROLE: entry skeptic (Stage F — Milestone `VSDD-DOCS-EVALS`, READ-ONLY on entries & code).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SKEPTIC-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-DOCS-EVALS.skeptic.md`.
- Do NOT edit entries, code, specs, or `plan.toml`. Do NOT run cargo or git write commands.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Entries to audit cold:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-DOCS-EVALS.entries.json`
- ALL `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-DOCS-EVALS-*.md`

Normative text & decisions to check against:
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md` (note lead decision approving local `1.0.14` workspace version alignment + offline deterministic eval defaults!)

Verify EVERY code/fixture/doc-example fact directly in `/data/git/vibevm` (`vibe-doc` `<example id="..." fixture="...">` + `examples/<fixture>/example.toml`, `trial_fold.rs` conventions, all 12 frozen `EVAL-01..12` IDs, test-name absence, shared-file serialization line, `impl/done` placement, zero open-decision words, no `...` in literal blocks). Save findings incrementally to `research/VSDD-DOCS-EVALS.skeptic.md` and include `## Verified` with 3 checked facts for every clean entry.

Finish with `worker_done` (at most 15 lines): problem counts by kind; entries without problems; any questions only lead/owner can answer.
Placement: this machine (local), the user named it.
