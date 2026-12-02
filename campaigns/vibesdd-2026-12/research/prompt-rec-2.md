##subagent-quiet-clause

ROLE: Stage F0 Spec Reconciler — Batch 2 (`PROP-087`, `PROP-088`, `PROP-084`, `PROP-091`).

STRICT LOCKS:
1. Edit ONLY these 4 files under `/data/git/vibevm/vibevm/vibespecs/common/` (NEVER touch your older worktree, Rust code, or other PROPs):
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-084-process-status.xml`
   - `/data/git/vibevm/vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`
2. Do NOT run git write commands or cargo builds. Do NOT spawn subagents. Do NOT read `PROP-055`.

Read:
- `/data/git/vibevm/campaigns/vibesdd-2026-12/DESIGN.md` (especially §11.2 F0-reconciled contracts!)
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/campaigns/vibesdd-2026-12/research/SYSTEM-SKEPTIC.md` (your assigned items below)
- The 4 PROP files listed above.

Apply ALL of these exact F0 reconciliations IN PLACE across your 4 files (preserving untouched `impl/done` facts verbatim):
- **F0-002 & F0-011 (`PROP-087#COVERAGE-*`):** Use acyclic provider inversion (`TraceCoverageProvider` implemented by `vibe-trace` over in-memory `host_map`, never `vibe-requirements -> vibe-trace`); expose map snapshot/provenance; match evidence by qualified item symbol + crate + revision (no bare `test` field collision), fail closed on ambiguous/mismatched evidence, and explicitly label/suppress evidence on dirty or `--against` replay trees; restrict MCP `coverage_query` `evidence` path to project root (`F0-019`).
- **F0-005 & F0-031 (`PROP-091#VIBESDD-BOOTSTRAP`, `#VIBESDD-BOOT-SNIPPET`):** Starter `principles.xml` is pure canonical title-only XML with ZERO XML comments (foldable without `fmt`); sample norms live in package-root `examples/` outside the scanned specs root (never scanned into `vibe units`/`requirements`), with one consistent path.
- **F0-007, F0-008, F0-009, F0-010, F0-032, F0-033 (`PROP-087`):**
  - Selection: open-only normal review; explicit native closed ID allowed for `--against` replay; `check --against <ref> <id>` takes an explicit native ID and puts `target_ref` + `target_oid` on the row without breaking no-flag output;
  - Shared pure step-7 preflight returning `writable_preview: "checked-ok" | "checked-refused" | "unchecked-refused-plan"`;
  - Exact truth table for `diff_mode`/`pinned_base_status`/nullable `unified_diff` across missing/refused/already-applied/resolved-base, canonical section rendering including model metadata + move parent + rename target in PR Markdown;
  - Exact expected-address denominator (`affected_addresses`/`new_addresses` handling nested add/remove, unchanged-address `move`, kind/state scope parity between `--change` and `--prefix`);
  - Replay freezes ONE resolved commit OID for all tree/blob reads while keeping current branch's open/closed delta+payloads separate; ordinary review handles dialect changes (`open_questions=[]`, two-way or verified lowered base; `--against` refuses dialects).
- **F0-014, F0-015, F0-016, F0-019, F0-027, F0-028, F0-035 (`PROP-088`, `PROP-084`, `PROP-091#VIBESDD-PROCESS`):**
  - Add exclusive `role = "intent"|"acceptance"|"work"` selector for native artifacts in `process.toml` (so `vibesdd.toml` matches manifest role paths cleanly);
  - Add optional `[bootstrap].default_process = "<name>"` written by `init --from-flow` into `[project].process` (registration alone never auto-selects);
  - Branch on selection origin: implicit uses built-ins without file lookup, explicit resolves `project > installed flow > built-in` and rejects mismatched built-ins; amend `PROP-084#STATUS-IS-READ-ONLY` and `#STATUS-REPORT` in place for authored/gated `/2` reads;
  - Cycle check = active DFS path (diamonds valid!); complete invalid-input priority table; define absent `delta.toml`/no-native-questions gate behavior; root-relative no-follow filesystem containment + rollback of own creations in bootstrap + `target-exists` refusal code on apply vs `planned/exists` on `--plan-only`.
- **F0-029, F0-030, F0-038 (`PROP-091#VIBESDD-SKILL-*`):** Fix Resume recipe in `vibesdd-build` (resume from work/diff/gates, allow scoped code/test writes, pass `--evidence`); fix child-accounting in `vibesdd-review-fold` (retained child or same-change `remove`, never heir alone; reconcile all stale ops before whole-file `pin --refresh`); spell `--from <origin-spec-address>` consistently.

Validate all 4 files with `python3` (`xml.etree.ElementTree.parse` + unique fact IDs). Finish with `worker_done` (at most 12 lines): exact facts updated per file and F0 IDs resolved.
Placement: this machine (local), the user named it.
