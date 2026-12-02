##subagent-quiet-clause

ROLE: entry reviser (Stage G — Milestone `VSDD-FOUNDATION`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/REVISER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-FOUNDATION-*.md`, `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-FOUNDATION.entries.json`, and dispositions in `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-FOUNDATION.skeptic.md`.
- Do NOT edit Rust code, PROPs, or `plan.toml`. Do NOT run cargo or git write commands.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Problem list to resolve (all 26 findings, verifying each in live code; Evidence Quorum required for any `rejected`):
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-FOUNDATION.skeptic.md`

Lead decisions to apply in addition (recorded in `research/DECISIONS.md`):
1. **Non-kebab project names (`INIT-2`):** On fresh `vibe init`, normalize an omitted directory-derived project `name` with the same `PackageName`-valid kebab slug rule (e.g. `42 Fleet` → `p-42-fleet`, empty → `project`) and validate explicit `--name` against `PackageName::parse` so every fresh project has a valid `spec://<group>/<name>/...` coordinate at minute 0, while preserving legacy reads of existing non-kebab `vibe.toml` manifests.
2. **Rollback threat model (`SPEC-NEW`, `SPEC-FMT`):** Unified bounded cooperative identity recheck: full preflight + exclusive creation + identity-verified rollback where OS supports it, and honest residual-path diagnostic without blind deletion on POSIX late errors (`remove_child_expected` unsupported).

Save as you go: update entry files, `research/VSDD-FOUNDATION.entries.json`, and mark every line in `research/VSDD-FOUNDATION.skeptic.md` `[x] fixed: ...` or `[x] rejected: <reason + evidence>`.
Finish with `worker_done` (at most 15 lines): fixed/rejected counts by kind; entries split/added; any open questions.
Placement: this machine (local), the user named it.
