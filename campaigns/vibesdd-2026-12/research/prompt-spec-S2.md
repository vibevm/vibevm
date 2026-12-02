##subagent-quiet-clause

ROLE: specification author (Stage D — `S2: VSDD-REVIEW & VSDD-PACKAGE`).

Your instruction is the brief file `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`; read it first and follow every rule literally.

Read:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SPEC-AUTHOR-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/CONTRACT-01.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (§1, §3, §7, §8, §10, §11)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/PLAN.md` (`VSDD-REVIEW`, `VSDD-PACKAGE`)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-084-process-status.xml` (style model)
- `/home/olegchir/vibevm-sdd-plan/vibesdd/audit/scout-core.json` & `scout-ecosystem.json`

Write (ONLY these two new files under `/data/git/vibevm`, NEVER in your older worktree):
1. `/data/git/vibevm/vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` (NEW) — normative facts for:
   - Unified read-only `vibe-change-review/1` (`vibe change review <ID>` / `diff` alias + MCP `change_review`) across text, `--json`, `--format markdown` (PR view), powered by `FoldEvaluation`;
   - Honest 2-way `current → proposed` + bounded read-only Git-blob 3-way `pinned-base → current → proposed` (verifying `unit_digest == base_pin`, else `base text unavailable`);
   - In-memory step-7 byte-stability (`writable_preview` / `fold-would-reformat`);
   - Merge-target integration replay (`--against <git-ref>` on `vibe change review` and `vibe change check`, read-only via git tree/blob objects without checkout mutation, working on both open and locally-closed changes, refusing missing ref with `replay-target-not-found`);
   - `S-4` projected + post-fold coverage (`vibe-coverage-report/1`, `vibe coverage`, MCP `coverage_query`) over an explicit expected-address denominator (`affected_addresses ∪ new_addresses` or `--prefix`) with 4 exact states (`target-missing-from-map`, `present-no-verifies-edge`, `edge-present-run-not-observed`, `verified-observed`).
2. `/data/git/vibevm/vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` (NEW) — normative facts for `org.vibevm.world/vibesdd` `v1.0.14`:
   - `kind = "flow"`, `min_vibe_version = "1.0.14"`, `requires` `git-practices`, `recommends` `multi-user-planning`;
   - Compact boot snippet (`≤500` tokens), `PROTOCOL.xml`, `AUTHORING-GUIDE.xml`, declarative `process.toml`, `[bootstrap]` with empty `principles.xml` (examples separate);
   - Exact 5 projected skills (`vibesdd-change`, `vibesdd-build` with Resume protocol, `vibesdd-review-fold` with integration replay, `vibesdd-inspect`, `vibesdd-adopt` with strict observe → owner-promote brownfield + Process Neon Mode 1/2 Track L referencing outward from `steward/plan.toml` to repo `chg-*`);
   - Zero unresolved references under `vibe-agent-projection` closure.

Validate both files with `python3` (`xml.etree.ElementTree.parse` + unique fact IDs). Do NOT run git write commands or cargo builds.
Finish with `worker_done` (at most 12 lines): paths; fact counts and IDs per file; any decisions added beyond `DESIGN.md`; any new error codes.
Placement: this machine (local), the user named it.
