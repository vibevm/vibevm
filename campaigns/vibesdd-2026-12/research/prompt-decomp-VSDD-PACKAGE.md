##subagent-quiet-clause

ROLE: decomposer (Stage E — Milestone `VSDD-PACKAGE`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECOMPOSER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-PACKAGE-*.md` and `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-PACKAGE.entries.json`.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT edit Rust code, Cargo files, PROPs, or `plan.toml`. Do NOT run cargo or git write commands. Do NOT spawn subagents. Do NOT read `PROP-055`.

Milestone: `VSDD-PACKAGE`
Cross-milestone capability deps (use capability IDs): `VSDD-FOUNDATION-LOCAL-CHANGE`, `VSDD-FOUNDATION-CHANGE-OP`, `VSDD-FOUNDATION-SPEC-NEW`, `VSDD-REVIEW-CLI-MCP`, `VSDD-REVIEW-COVERAGE-S4`, `VSDD-PROCESS-AUTHORED`, `VSDD-PROCESS-GATES`, `VSDD-PROCESS-BOOTSTRAP`, `VSDD-INSPECTORS-S1-WHERE`, `VSDD-INSPECTORS-S2-TREE`.

Capabilities (size entries <= 500 changed lines, 1 observable behaviour; every entry MUST have a real executable Rust/CLI test through `bash tools/cargo-test-ran.sh` verifying package manifest parse, closure, boot-snippet budget, bootstrap foldability, and `vibe check`!):
- `VSDD-PACKAGE-CORE`: Create `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/` with `vibe.toml` (`kind = "flow"`, `min_vibe_version = "1.0.14"`, `requires` `git-practices`, `recommends` `multi-user-planning`, `[boot_snippet]`, `[bootstrap]` with `default_process = "vibesdd"` and canonical title-only comment-free `bootstrap/principles.xml` per `F0-005`, `[[process]]` `vibesdd` using native `role = "..."` selectors per `F0-014`), compact boot snippet `≤500` tokens, `PROTOCOL.xml`, `AUTHORING-GUIDE.xml`, `vibevm/vibespecs/processes/vibesdd.toml`, and package-root `examples/` outside the scanned specs root (`F0-031`). Include a Rust integration test asserting `vibe check`, `vibe spec fmt --check` on `bootstrap/principles.xml`, first pinned `add` fold into it, and zero leakage of `examples/` into `vibe units`/`requirements`!
- `VSDD-PACKAGE-SKILLS`: Create all 5 surgical projected skills under `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibevm/vibespecs/skills/` (`vibesdd-change`, `vibesdd-build` with Resume + `--evidence` per `F0-029`, `vibesdd-review-fold` with integration replay + exact child-accounting per `F0-030`, `vibesdd-inspect`, `vibesdd-adopt` with strict observe → owner-promote brownfield + Process Neon Mode 1/2 Track L referencing outward from `steward/plan.toml`), self-contained `references/` inside each skill tree, and a Rust integration test verifying `vibe-agent-projection` closure (`0 unresolved references`) and manifest skill validation!

Normative text (read all of it; PROP wins over DESIGN):
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml` (`#BOOTSTRAP-MANIFEST`, `#AUTHORED-PROCESS-*`)

Read also:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §7 K-1, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-PACKAGE`)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- Existing flow package precedent: `/data/git/vibevm/vibevm/vibepacks/org.vibevm.world/multi-user-planning/v1.0.13/vibe.toml` and `git-practices/v1.0.13/vibe.toml`
- Two format models: `/data/git/vibevm/campaigns/polyglot-platform-2026-11/entries/POLY-COEXIST-LOST-BLOCK-1.md` and `/data/git/vibevm/campaigns/advanced-architecture-2026-11/entries/ADV-SDD-CHANGE-READ-1.md`

Save as you go: write each `VSDD-PACKAGE-*.md` file immediately and rewrite `research/VSDD-PACKAGE.entries.json` after every entry!
Finish with `worker_done` (at most 20 lines): entries per capability; every decision added; questions for lead with default used; any code fact contradicting DESIGN/PROP.
Placement: this machine (local), the user named it.
