##subagent-quiet-clause

ROLE: decomposer (Stage E — Milestone `VSDD-DOCS-EVALS`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECOMPOSER-BRIEF.md`; read it first and follow every rule literally.

STRICT LOCKS:
- Write ONLY `/data/git/vibevm/campaigns/vibesdd-2026-12/entries/VSDD-DOCS-EVALS-*.md` and `/data/git/vibevm/campaigns/vibesdd-2026-12/research/VSDD-DOCS-EVALS.entries.json`.
- Read code and specs EXCLUSIVELY from `/data/git/vibevm` (`017ef2917` + reconciled `PROP-*`), NEVER from your older worktree.
- Do NOT edit Rust code, Cargo files, PROPs, or `plan.toml`. Do NOT run cargo or git write commands. Do NOT spawn subagents. Do NOT read `PROP-055`.

Milestone: `VSDD-DOCS-EVALS`
Cross-milestone capability deps (use capability IDs): `VSDD-FOUNDATION-INIT`, `VSDD-FOUNDATION-SPEC-NEW`, `VSDD-FOUNDATION-SPEC-FMT`, `VSDD-FOUNDATION-LOCAL-CHANGE`, `VSDD-FOUNDATION-CHANGE-OP`, `VSDD-REVIEW-CLI-MCP`, `VSDD-REVIEW-REPLAY`, `VSDD-REVIEW-COVERAGE-S4`, `VSDD-PROCESS-AUTHORED`, `VSDD-PROCESS-GATES`, `VSDD-PROCESS-MCP`, `VSDD-PROCESS-BOOTSTRAP`, `VSDD-INSPECTORS-TOMBSTONE-CODE`, `VSDD-INSPECTORS-S1-WHERE`, `VSDD-INSPECTORS-S2-TREE`, `VSDD-INSPECTORS-S3-COMPAT`, `VSDD-INSPECTORS-HELP`, `VSDD-SPECDOC5-SLOTS-FOLD`, `VSDD-PACKAGE-CORE`, `VSDD-PACKAGE-SKILLS`.

Capabilities (size entries <= 500 changed lines, 1 observable behaviour):
- `VSDD-DOCS-LESSON`: Author executable tutorial `vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibevm/vibespecs/start/vibesdd-first-hour.xml` with `>= 8` isolated `<example id="..." fixture="...">` blocks + package-root `examples/<fixture>/example.toml` fixtures (`schema = 1`), plus a Rust test running `vibe doc check --examples` on that page asserting `matched >= 8`, `differ == 0`, `failed == 0`, `skipped == 0`!
- `VSDD-DOCS-EVALS`: Create deterministic 12-case eval corpus under `fixtures/vibesdd-evals/` with exact frozen IDs `EVAL-01-greenfield-init-bootstrap` .. `EVAL-12-interrupted-session-resume` (per `PROP-092` & `DECISIONS.md`), manifest + oracle + randomized presentation-order blind-reviewer fixture, plus Rust verification test checking all 12 fixtures & deterministic grader contracts!
- `VSDD-DOCS-TRIALS`: Create end-to-end Rust acceptance trial suite `crates/vibe-cli/tests/trial_vibesdd.rs` (split cleanly across 2–3 entries so each stays under 500 lines) exercising ALL 10 acceptance trials (`Trial 1`..`Trial 10` per `PROP-092#TRIALS-LIST` and `PLAN.md`) against the real `vibe` binary (seeded inputs allowed, real binaries produce every tested output per `F0-036`, Trial 1 explicitly runs `spec new`, Trial 5 includes an unrelated stale pin per `F0-030`/`F0-031`)!

Normative text (read all of it; PROP wins over DESIGN):
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml`

Read also:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §7 K-2, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-DOCS-EVALS` and Ten Acceptance Trials)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- Executable doc example precedent: `/data/git/vibevm/vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13/vibevm/vibespecs/start/first-project.xml` and `examples/empty/example.toml`
- Acceptance trial precedent: `/data/git/vibevm/crates/vibe-cli/tests/trial_fold.rs`
- Two format models: `/data/git/vibevm/campaigns/polyglot-platform-2026-11/entries/POLY-COEXIST-LOST-BLOCK-1.md` and `/data/git/vibevm/campaigns/advanced-architecture-2026-11/entries/ADV-SDD-CHANGE-READ-1.md`

Save as you go: write each `VSDD-DOCS-EVALS-*.md` file immediately and rewrite `research/VSDD-DOCS-EVALS.entries.json` after every entry!
Finish with `worker_done` (at most 20 lines): entries per capability; every decision added; questions for lead with default used; any code fact contradicting DESIGN/PROP.
Placement: this machine (local), the user named it.
