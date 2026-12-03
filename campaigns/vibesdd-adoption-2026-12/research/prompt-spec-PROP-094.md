##subagent-quiet-clause

You are a Spec Author in Process Neon Mode 2 (`VIBESDD-ADOPTION`, Stage D). You have no memory of the lead's conversation; this prompt and the files it names are everything you know.

**Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SPEC-AUTHOR-BRIEF.md`; read it first.**

ROLE: specification author (`PROP-094`).

Read ONLY from `/data/git/vibevm` (baseline `04a7a88ee48c460d3547cbfea075ed0f06b4e653`):
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SPEC-AUTHOR-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/scout-ecosystem.json`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` (house XML style model — do NOT modify `PROP-091`!)
- `/data/git/vibevm/vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.13/vibe.toml` and `rules/decomposing.md`
- `/data/git/vibevm/vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native/v1.0.13/vibe.toml` and `rust-ai-native-lang/v1.0.13/vibevm/vibespecs/skills/rust-ai-native-terraform/SKILL.md`
- `/home/olegchir/vibevm-sdd-plan/process-neon/process.md` (skim §§0, 4.1, 5.1, 5.2, 6.1, 9.3, 14)

Write ONLY `/data/git/vibevm/vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml`.

Required fact IDs (all MUST appear verbatim with `fact="true" status="spec/done"`):
- `NEON-WORKING-RULES-1014`
- `VIBESDD-1015-SURFACE`
- `STACK-ACCELERATOR-SEAM`
- `HOST-BRIDGE-MIXED`

Ensure `VIBESDD-1015-SURFACE` explicitly keeps `org.vibevm.world/vibesdd@1.0.14` immutable on disk, sets `min_vibe_version = "1.0.14"`, ships 6 skills (adding `vibe-workflow-driver`), and provides CLI-bootstrap for unsupported skill-projection clients (`Cursor`, `Antigravity`, `Claude Desktop`). Ensure `NEON-WORKING-RULES-1014` explicitly fixes the stale `1.0.12` boot paths, maps Neon `waits for the owner` to steward `blocked`, keeps Neon role cards on-demand (zero unconditional boot bloat), and keeps local transport policies outside universal packages. Ensure `STACK-ACCELERATOR-SEAM` covers `rust-ai-native`, `typescript-ai-native`, and `go-ai-native` with zero hard dependency in core. Validate XML well-formedness and unique fact IDs via `python3` before finishing.

Final message (at most 12 lines): file path, fact count, all fact IDs on one line, any added decisions/codes, validation result.
