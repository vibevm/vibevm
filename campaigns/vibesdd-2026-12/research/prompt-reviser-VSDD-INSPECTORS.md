##subagent-quiet-clause

ROLE: entry reviser (Stage G — Milestone `VSDD-INSPECTORS`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/REVISER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-INSPECTORS-*.md`, `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-INSPECTORS.entries.json`, and dispositions in `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-INSPECTORS.skeptic.md`.
- Do NOT edit Rust code, PROPs, or `plan.toml`. Do NOT run cargo or git write commands.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + updated `PROP-089`/`079`), NEVER from your older worktree.
- Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Problem list to resolve (all 33 findings, verifying each in live code; Evidence Quorum required for any `rejected`):
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-INSPECTORS.skeptic.md`

Lead decisions to apply in addition (recorded in `research/DECISIONS.md` and updated `PROP-089`):
1. `PROP-089#HELP-HEADING-GROUPS` was updated in place to `vibe process status --change <id>`; ensure `VSDD-INSPECTORS-HELP-1` matches `--change <id>`.
2. Keep `VSDD-SPECDOC5-READERS` as sole owner of `mdspec/lines.rs` `/5` heading adapter (no duplicate edit).

Save as you go: update entry files, `research/VSDD-INSPECTORS.entries.json`, and mark every line in `research/VSDD-INSPECTORS.skeptic.md` `[x] fixed: ...` or `[x] rejected: <reason + evidence>`.
Finish with `worker_done` (at most 15 lines): fixed/rejected counts by kind; entries split/added; any open questions.
Placement: this machine (local), the user named it.
