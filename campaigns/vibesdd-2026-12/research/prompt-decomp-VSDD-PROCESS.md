##subagent-quiet-clause

ROLE: decomposer (Stage E — Milestone `VSDD-PROCESS`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECOMPOSER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-PROCESS-*.md` and `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-PROCESS.entries.json`.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT edit Rust code, Cargo files, PROPs, or `plan.toml`. Do NOT run cargo or git write commands. Do NOT spawn subagents. Do NOT read `PROP-055`.

Milestone: `VSDD-PROCESS`
Capabilities (size your entries <= 500 changed lines, 1 observable behaviour; note entry-level dep on `VSDD-FOUNDATION-PREP` for shared CLI/MCP registration files and `VSDD-FOUNDATION-INIT` for `init --from-flow`!):
- `VSDD-PROCESS-AUTHORED`: `crates/vibe-dialect/src/process.rs` (keeping `process.rs` with child modules `authored.rs`, `gates.rs` and `Cow<'static, str>` per `F0-027`): `process.toml` schema 1 parser/validator (unique IDs, active-path DFS cycle check allowing diamonds `process-cycle`, `role = "intent"|"acceptance"|"work"` native selector exclusive with `patterns` per `F0-014`), explicit vs implicit selection origin (`project > installed flow > built-in` vs built-in without file lookup per `F0-016`), `[[process]]` manifest declaration in `vibe-core/src/manifest/package/`, root-relative containment (`F0-019`).
- `VSDD-PROCESS-GATES`: Pure read-only gate definitions in `vibe-dialect` + observation wiring in `vibe-requirements/src/process.rs` (`no-open-questions`, `non-empty-artifact`, `pins-fresh`, `review-recorded`, absent `delta.toml` handling, never changing `done/ready/waiting`), `vibe-process-status/2` (`--with-gates` or gates declared, keeping `v1` compat when absent), CLI `vibe process status --with-gates`.
- `VSDD-PROCESS-MCP`: MCP tool `process_status` (`crates/vibe-mcp/src/tools/process_status.rs`) with CLI/MCP parity, `default_tools`, `skill_template.md`, `tools_oracle.rs` (depends on `VSDD-FOUNDATION-PREP` and `VSDD-PROCESS-GATES`).
- `VSDD-PROCESS-BOOTSTRAP`: `[bootstrap]` table in `vibe-core/src/manifest/package/` (flow-only, optional `default_process`, containment & uniqueness validation), `crates/vibe-workspace/src/bootstrap.rs` (preview + create-only atomic all-or-nothing copy with rollback of own creations on error, `target-exists` refusal on apply vs `planned/exists` on `--plan-only`), `vibe flow bootstrap <pkg> [--plan-only]` + `vibe init --from-flow <pkg>` (depends on `VSDD-FOUNDATION-PREP` and `VSDD-FOUNDATION-INIT`).

Normative text (read all of it; PROP wins over DESIGN where more precise):
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-084-process-status.xml`

Read also:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §4, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-PROCESS`)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- Two format models: `/data/git/vibevm/campaigns/polyglot-platform-2026-11/entries/POLY-COEXIST-LOST-BLOCK-1.md` and `/data/git/vibevm/campaigns/advanced-architecture-2026-11/entries/ADV-SDD-CHANGE-READ-1.md`
- The exact Rust files under `/data/git/vibevm/crates/` your entries touch (verify `wc -l`, signatures, struct literals, exhaustive matches!).

Save as you go: write each `VSDD-PROCESS-*.md` file immediately and rewrite `research/VSDD-PROCESS.entries.json` after every entry!
Finish with `worker_done` (at most 20 lines): entries per capability; every decision added; questions for lead with default used; any code fact contradicting DESIGN/PROP.
Placement: this machine (local), the user named it.
