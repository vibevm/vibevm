##subagent-quiet-clause

You are the **fresh-context Stage F Entry Skeptic** for Milestone 4 **`ADOPT-EXTERNAL`** (`PROP-096`) of campaign `VIBESDD-ADOPTION`.
Follow `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SKEPTIC-BRIEF.md` strictly.

### Canonical Inputs (Read ONLY from `/data/git/vibevm` — NEVER your own worktree!)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SKEPTIC-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-EXTERNAL.entries.json`
- Every entry file named in `ADOPT-EXTERNAL.entries.json` under `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/`
- Any baseline files under `/data/git/vibevm` needed to verify EVERY code fact (`crates/vibe-mcp/src/lib.rs`, `tools.rs`, `tests/strict_arguments_sweep.rs`, `crates/vibe-dialect/src/openspec/`, `speckit/`, `crates/vibe-core/src/manifest/change/work.rs`)! Do NOT read `PROP-055`.

### Specific Milestone 4 Traps to Hunt Aggressively
1. **F0-018 (`vibe-mcp/src/lib.rs` 598 lines & 7 tools & `strict_arguments_sweep.rs`):** Does the FIRST entry of `MCP-WORKFLOW-PROMPTS` extract a behavior-preserving helper from `crates/vibe-mcp/src/lib.rs` BEFORE registering tools/prompts so `lib.rs` stays strictly <= 600 lines? Are ALL **7** tools (`workflow_start|status|next|decide|move|diagnose|slop`) registered, wired into `strict_arguments_sweep.rs`, confined to server root, adapting `StepPrompt` -> `PROP-018` `Intent` strictly in transport, with CLI JSON parity on success AND refusal?
2. Are `prompts/list` and `prompts/get` strictly read-only (`workflow_step` with `session_id` + `step_id`), advertised in `initialize` capabilities, returning `WF-PROMPT-NOT-FOUND` on unknown prompt/session/step, retaining 2024-11-05 handshake tests?
3. **F0-010 & F0-013 (Brownfield prerequisites & selection != confirmation & closed `work.toml`):** Do `TRACK-F-EXTERNAL-SDD` and `TRACK-R-BROWNFIELD` keep preview / `no norm yet` usable with zero writes, refuse promotion without explicit enrollment/target-doc/git-base (`WF-PREREQUISITE-MISSING`), link portable observation sidecar ONLY through existing schema-1 `work.toml` fields (NEVER loosening `deny_unknown_fields`), and prove that `AutoYolo` NEVER fabricates a missing domain-owner selection (`WF-MISSING-SELECTION`)?
4. **F0-012 & F0-020:** Does any entry accidentally modify `vibesdd/v1.0.15/` or `fixtures/vibesdd-evals/` (BOTH FORBIDDEN)? Do `MIG-01..05` register additively in shared `fixtures/vibesdd-adoption-evals/{manifest.toml,check.py}` with serialization lines preserving `DESLOP-01..03`, and cover both empty native state and existing unenrolled manifest?
5. Are all 6 `PROP-096` facts flipped to `impl/done` on the exact completing entry? Are cross-milestone `depends_on` strictly valid capability (`group`) IDs?
6. Check zero open-decision words, exact `title == Outcome`, `cargo-test-ran.sh`, shared-file serialization lines, realistic <= 500 line sizing, and zero ID collisions!

### Output (Write ONLY this file)
`/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-EXTERNAL.skeptic.md`
Save incrementally, list every real finding in the exact brief format, and include the `## Verified` section with 3 verified baseline code facts for every clean entry.
