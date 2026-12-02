##subagent-quiet-clause

ROLE: entry reviser (Stage G — Milestone `VSDD-DOCS-EVALS`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/REVISER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-DOCS-EVALS-*.md`, `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-DOCS-EVALS.entries.json`, and dispositions in `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-DOCS-EVALS.skeptic.md`.
- Do NOT edit Rust code, PROPs, or `plan.toml`. Do NOT run cargo or git write commands.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-092`), NEVER from your older worktree.
- Do NOT spawn subagents, do NOT use the network, do NOT read `PROP-055`.

Problem list to resolve (all 25 findings, verifying each in live code; Evidence Quorum required for any `rejected`):
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-DOCS-EVALS.skeptic.md`

Lead decisions to apply in addition (recorded in `research/DECISIONS.md`):
1. Local `1.0.14` workspace version alignment is owned inside capability `VSDD-PACKAGE-CORE` — depend on capability ID `VSDD-PACKAGE-CORE` wherever `1.0.14` binary version is required.
2. Paired B/C eval receipts are produced offline by a deterministic local Rust/CLI harness invoking the real compiled `vibe` binary + MCP stdio server at identical binary capabilities (zero network calls), explicitly separated from future live human/LLM blind-review trials.

Save as you go: update entry files, `research/VSDD-DOCS-EVALS.entries.json`, and mark every line in `research/VSDD-DOCS-EVALS.skeptic.md` `[x] fixed: ...` or `[x] rejected: <reason + evidence>`.
Finish with `worker_done` (at most 15 lines): fixed/rejected counts by kind; entries split/added; any open questions.
Placement: this machine (local), the user named it.
