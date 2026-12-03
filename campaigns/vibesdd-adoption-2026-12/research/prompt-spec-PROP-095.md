##subagent-quiet-clause

You are a Spec Author in Process Neon Mode 2 (`VIBESDD-ADOPTION`, Stage D). You have no memory of the lead's conversation; this prompt and the files it names are everything you know.

**Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SPEC-AUTHOR-BRIEF.md`; read it first.**

ROLE: specification author (`PROP-095`).

Read ONLY from `/data/git/vibevm` (baseline `04a7a88ee48c460d3547cbfea075ed0f06b4e653`):
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SPEC-AUTHOR-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/scout-kernel.json`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` (house XML style model)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` and `PROP-089-system-inspectors-and-facade.xml` and `PROP-044-change-native-formats.xml` (locked contracts)

Write ONLY `/data/git/vibevm/vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`.

Required fact IDs (all MUST appear verbatim with `fact="true" status="spec/done"`):
- `SLOP-OBSERVATIONAL-TELEMETRY`
- `SLOP-AUTO-CONTROL`
- `SLOP-TRINITY-DCE-DSE-DTE`
- `SLOP-COLD-SKEPTIC`
- `SLOP-BEHAVIORAL-WITNESS-AND-FOLD`
- `TRACK-U-COMPOSITIONAL-UPGRADE`
- `DESLOP-EVAL-CORPUS`

Ensure `SLOP-TRINITY-DCE-DSE-DTE` rigorously specifies all 3 optimization passes — **DCE** (Dead Code Elimination), **DSE** (Dead Spec Elimination), and **DTE** (Dead Test Elimination: mock-mirrors, orphan zombie tests, redundant clones, unjustified ignored tests) — plus all 7 dispositions (`essential-contract`, `merge-duplicate`, `demote-to-design`, `retire-zombie`, `tautology-drop`, `drift-conflict`, `defer-unchanged`) on bounded cohorts. Ensure `SLOP-AUTO-CONTROL` specifies `AutoControlMode` (`advisory` [default] | `enforce-ratchet`) and `tools/vibe-slop-check.sh`. Ensure `SLOP-COLD-SKEPTIC` specifies diff-impact triggers, standalone review packet, fresh-agent-OR-human satisfaction, and the optional Antigravity-lead -> Claude Code worker profile. Ensure `DESLOP-EVAL-CORPUS` lives in `fixtures/vibesdd-adoption-evals/` without touching `PROP-092`'s 12 cases. Validate XML well-formedness and unique fact IDs via `python3` before finishing.

Final message (at most 12 lines): file path, fact count, all fact IDs on one line, any added decisions/codes, validation result.
