##subagent-quiet-clause

ROLE: entry reviser (Stage G — Milestone `VSDD-PACKAGE`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/REVISER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-PACKAGE-*.md`, `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-PACKAGE.entries.json`, and dispositions in `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-PACKAGE.skeptic.md`.
- Do NOT edit Rust code, PROPs, or `plan.toml`. Do NOT run cargo or git write commands.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-091`/`088`), NEVER from your older worktree.
- Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Problem list to resolve (all 10 findings, verifying each in live code; Evidence Quorum required for any `rejected`):
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-PACKAGE.skeptic.md`

Lead decisions to apply in addition (see `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`):
- Add a tiny prerequisite entry `VSDD-PACKAGE-CORE-0` (or `VSDD-PACKAGE-VERSION-1` under capability `VSDD-PACKAGE-CORE` with `order: 5`) if `VSDD-PACKAGE-CORE-1` tests `min_vibe_version = "1.0.14"` against the real compiled `vibe` binary: bump `[workspace.package].version = "1.0.14"` locally in `/data/git/vibevm/Cargo.toml` (no publish/push, conditional check verifying `vibe --version` prints `1.0.14`) so offline `VSDD-PACKAGE-CORE-1` and `VSDD-DOCS-TRIALS` genuinely satisfy `min_vibe_version = "1.0.14"` without version-bypass hacks!

Save as you go: update entry files, `research/VSDD-PACKAGE.entries.json`, and mark every line in `research/VSDD-PACKAGE.skeptic.md` `[x] fixed: ...` or `[x] rejected: <reason + evidence>`.
Finish with `worker_done` (at most 15 lines): fixed/rejected counts by kind; entries split/added; any open questions.
Placement: this machine (local), the user named it.
