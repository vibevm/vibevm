##subagent-quiet-clause

ROLE: entry reviser (Stage G — Milestone `VSDD-REVIEW`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/REVISER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-REVIEW-*.md`, `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-REVIEW.entries.json`, and dispositions in `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-REVIEW.skeptic.md`.
- Do NOT edit Rust code, PROPs, or `plan.toml`. Do NOT run cargo or git write commands.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-087`/`080`), NEVER from your older worktree.
- Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Problem list to resolve (all 28 findings, verifying each in live code; Evidence Quorum required for any `rejected`):
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-REVIEW.skeptic.md`

Decisions to apply: see `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md` (approved D5 defaults).

Save as you go: update entry files, `research/VSDD-REVIEW.entries.json`, and mark every line in `research/VSDD-REVIEW.skeptic.md` `[x] fixed: ...` or `[x] rejected: <reason + evidence>`.
Finish with `worker_done` (at most 15 lines): fixed/rejected counts by kind; entries split/added; any open questions.
Placement: this machine (local), the user named it.
