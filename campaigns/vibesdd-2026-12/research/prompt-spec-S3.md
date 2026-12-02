##subagent-quiet-clause

ROLE: specification author (Stage D — `S3: VSDD-PROCESS`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`; read it first and follow every rule literally.

Read:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (§1, §4, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-PROCESS`)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-084-process-status.xml`
- `/home/olegchir/vibevm-sdd-plan/vibesdd/audit/scout-core.json` & `scout-ecosystem.json`

Write (ONLY these two files under `/data/git/vibevm`, NEVER in your older worktree):
1. `/data/git/vibevm/vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml` (NEW) — normative facts for:
   - Authored `process.toml` (`schema = 1`): artifact ordering, `needs` cycle check (`process-cycle`), unknown process refusal (`process-unknown`), precedence (project `vibevm/vibespecs/processes/<name>.toml` → installed flow packages declaring `[[process]]` → built-in `native`/`spec-driven`/`core`);
   - Declarative read-only gates (`no-open-questions`, `non-empty-artifact`, `pins-fresh`, `review-recorded`) reported separately from file presence (`vibe-process-status/2` when `--with-gates` or gates declared, keeping `vibe-process-status/1` backward compatible when absent);
   - MCP `process_status` tool (`{ change, with_gates? }`) with CLI/MCP parity;
   - Generic flow `[bootstrap]` manifest table (`kind = "flow"` only, no path traversal, existing sources, unique targets), `vibe flow bootstrap <pkg> [--plan-only]` (preview + all-or-nothing create-only `target-exists` collision refusal), and `vibe init --from-flow <pkg>`.
2. `/data/git/vibevm/vibevm/vibespecs/common/PROP-084-process-status.xml` (IN-PLACE AMENDMENT) — update `#PROCESS-IS-EDITION-DATA`, `#PROCESS-AUTHORED-FILES`, and `#PROCESS-GATES` in place so they cleanly reference `PROP-088` without contradicting it; preserve all untouched `impl/done` facts verbatim!

Validate both files with `python3` (`xml.etree.ElementTree.parse` + unique fact IDs). Do NOT run git write commands or cargo builds.
Finish with `worker_done` (at most 12 lines): paths; fact counts and IDs per file; any decisions added beyond `DESIGN.md`; any new error codes.
Placement: this machine (local), the user named it.
