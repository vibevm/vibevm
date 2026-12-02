##subagent-quiet-clause

ROLE: entry reviser (Stage G — Milestone `VSDD-PROCESS`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/REVISER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-PROCESS-*.md`, `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-PROCESS.entries.json`, and dispositions in `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-PROCESS.skeptic.md`.
- Do NOT edit Rust code, PROPs, or `plan.toml`. Do NOT run cargo or git write commands.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + updated `PROP-088`/`084`), NEVER from your older worktree.
- Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Problem list to resolve (all 38 findings, verifying each in live code; Evidence Quorum required for any `rejected`):
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-PROCESS.skeptic.md`

Lead decisions to apply in addition (recorded in `research/DECISIONS.md` and updated `PROP-088`):
1. `PROP-088#FLOW-BOOTSTRAP-COMMAND` has been updated in place: allow uncontended POSIX apply with full preflight + exclusive creation + honest residual-path diagnostic on late errors (no blind deletion where `remove_child_expected` is `Unsupported`). Fix `VSDD-PROCESS-BOOTSTRAP-5` so Linux/macOS uncontended apply succeeds!
2. Fact promotions: promote `PROP-088#BOOTSTRAP-MANIFEST` in `VSDD-PROCESS-BOOTSTRAP-7`, `PROP-088#FLOW-BOOTSTRAP-COMMAND` in `VSDD-PROCESS-BOOTSTRAP-6`, and add join entry `VSDD-PROCESS-BOOTSTRAP-8` (depending on `VSDD-PROCESS-BOOTSTRAP-7` and `VSDD-PROCESS-MCP-1`) to verify & promote `PROP-088#PROCESS-SCOPE`.
3. Cross-milestone capability dependencies: use capability IDs (`VSDD-FOUNDATION-PREP`, `VSDD-FOUNDATION-INIT`) for dependencies on `VSDD-FOUNDATION` (never hardcoded entry IDs of another milestone).

Save as you go: update entry files, `research/VSDD-PROCESS.entries.json`, and mark every line in `research/VSDD-PROCESS.skeptic.md` `[x] fixed: ...` or `[x] rejected: <reason + evidence>`.
Finish with `worker_done` (at most 15 lines): fixed/rejected counts by kind; entries split/added; any open questions.
Placement: this machine (local), the user named it.
