##subagent-quiet-clause

ROLE: entry skeptic (Stage F — Milestone `VSDD-INSPECTORS`, READ-ONLY on entries & code).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SKEPTIC-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-INSPECTORS.skeptic.md`.
- Do NOT edit entries, code, specs, or `plan.toml`. Do NOT run cargo or git write commands.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Entries to audit cold:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-INSPECTORS.entries.json`
- ALL `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-INSPECTORS-*.md`

Normative text & decisions to check against:
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml` (NOTE: Lead just updated `#HELP-HEADING-GROUPS` in place to `vibe process status --change <id>`; flag `VSDD-INSPECTORS-HELP-1` if it still has positional `<id>` so Reviser updates it!)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`

Verify EVERY code fact (`wc -l`, signatures, variants, JTD/vendor sync, struct literals, exhaustive matches, test-name absence, shared-file serialization line, `impl/done` placement, zero open-decision words, no `...` in literal blocks) directly in `/data/git/vibevm`. Save findings incrementally to `research/VSDD-INSPECTORS.skeptic.md` and include `## Verified` with 3 checked code facts for every clean entry.

Finish with `worker_done` (at most 15 lines): problem counts by kind; entries without problems; any questions only lead/owner can answer.
Placement: this machine (local), the user named it.
