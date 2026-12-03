##subagent-quiet-clause

You are a Spec Author in Process Neon Mode 2 (`VIBESDD-ADOPTION`, Stage D). You have no memory of the lead's conversation; this prompt and the files it names are everything you know.

**Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SPEC-AUTHOR-BRIEF.md`; read it first.**

ROLE: specification author (`PROP-096`).

Read ONLY from `/data/git/vibevm` (baseline `04a7a88ee48c460d3547cbfea075ed0f06b4e653`):
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SPEC-AUTHOR-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/scout-kernel.json`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/scout-ecosystem.json`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` (house XML style model)
- `/data/git/vibevm/crates/vibe-dialect/src/lib.rs` and `crates/vibe-mcp/src/lib.rs` (exact existing seams)

Write ONLY `/data/git/vibevm/vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`.

Required fact IDs (all MUST appear verbatim with `fact="true" status="spec/done"`):
- `MCP-WORKFLOW-TOOLS`
- `MCP-NATIVE-PROMPTS`
- `TRACK-F-DIALECT-BRIDGE`
- `TRACK-F-KIRO-AND-SCHEMAS`
- `TRACK-R-BROWNFIELD-RECOVERY`
- `MIG-EVAL-CORPUS`

Ensure `MCP-NATIVE-PROMPTS` explicitly keeps `prompts/list` and `prompts/get` strictly read-only (never advancing workflow state on list/get!) and puts dispatch in `crates/vibe-mcp/src/prompts.rs` to respect the 600-line `conform.toml` budget (`lib.rs` is 598 lines!). Ensure `TRACK-F-DIALECT-BRIDGE` explicitly reuses `vibe-dialect` OpenSpec 2.2 (`changes/archive/`) and SpecKit 1.4 lowering for non-destructive Reflexion preview + staged pinned fold into native SpecDoc5 (never direct baseline bypass). Ensure `TRACK-R-BROWNFIELD-RECOVERY` follows `change -> build -> review/fold` order and bridges optional `BROWNFIELD-PROTOCOL-v0.1` inventories when `org.vibevm.ai-native/*` is installed. Validate XML well-formedness and unique fact IDs via `python3` before finishing.

Final message (at most 12 lines): file path, fact count, all fact IDs on one line, any added decisions/codes, validation result.
