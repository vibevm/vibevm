##subagent-quiet-clause

You are updating **Milestone 3 (`ADOPT-ANTISLOP`) and Milestone 4 (`ADOPT-EXTERNAL`)** entries of `VIBESDD-ADOPTION` to enforce the Owner's `PROP-043` fact-syntax & `requires="..."` directive across ALL reversing, migration, distillation, upgrade, and eval algorithms.
Read ONLY from `/data/git/vibevm` (NEVER from your own worktree). Never edit Rust code, specs (`PROP-093..096` are already updated!), or `plan.toml`.

### Required Inputs to Read First (from `/data/git/vibevm`)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md` (§1.11 and §2)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md` (latest entry)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`
- Affected entries under `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/`:
  - M3: `SLOP-TELEMETRY-RATCHET-1.md`, `SLOP-TELEMETRY-RATCHET-2.md`, `SLOP-TRACK-D-ENGINE-1.md`, `SLOP-TRACK-D-ENGINE-2.md`, `SLOP-TRACK-D-ENGINE-4.md`, `SLOP-TRACK-D-ENGINE-5.md`, `SLOP-TRACK-D-ENGINE-6.md`, `TRACK-U-UPGRADE-3.md`, `TRACK-U-UPGRADE-4.md`, `DESLOP-EVALS-3.md`, `DESLOP-EVALS-4.md`
  - M4: `MCP-WORKFLOW-PROMPTS-3.md`, `MCP-WORKFLOW-PROMPTS-5.md`, `TRACK-F-EXTERNAL-SDD-1.md`, `TRACK-F-EXTERNAL-SDD-2.md`, `TRACK-F-EXTERNAL-SDD-3.md`, `TRACK-F-EXTERNAL-SDD-4.md`, `TRACK-F-EXTERNAL-SDD-5.md`, `TRACK-R-BROWNFIELD-1.md`, `TRACK-R-BROWNFIELD-2.md`, `MIG-EVALS-1.md`, `MIG-EVALS-2.md`

### Exact Surgical Updates to Make (Preserve `title == Outcome`, `Write`, `Check`, serialization footers, and <= 500 line budgets!)

#### Part A — Synchronize ALL literal `PROP-095`/`PROP-096`/`PROP-093` status flips to preserve `requires="..."` byte-for-byte (`PROP-043#TERMINAL-FOLD-LAW`):
- Every completing entry replacing `<FID fact="true" status="spec/done">` -> `<FID fact="true" status="impl/done">` MUST include the exact `requires="..."` attribute now present on that fact:
  - `requires="implementation,verification"` on all 6 engine/CLI facts in `PROP-095`, all 5 engine/MCP facts in `PROP-096`, and `WF-CRATE-LAYERING` / `WF-CLI-SURFACE` in `PROP-093` (`MCP-WORKFLOW-PROMPTS-3`).
  - `requires="verification"` on `DESLOP-EVAL-CORPUS` (`DESLOP-EVALS-4`) and `MIG-EVAL-CORPUS` (`MIG-EVALS-2`).

#### Part B — Milestone 3 (`ADOPT-ANTISLOP`) `PROP-043` fact-syntax checks:
1. **`SLOP-TELEMETRY-RATCHET-1.md`:** Add observational `PROP-043` fact-hygiene signals via `progress-core` (`unclassified` facts missing `requires`, invalid `requires` on `*/void`, and mismatches between `requires` kinds and observed edges) with explicit denominators and assertions in the telemetry test.
2. **`SLOP-TRACK-D-ENGINE-4.md`, `-5.md`, `-6.md`:** Require every `Track D` fold to pass `progress-core` validation before staging/apply:
   - `Retext` / enclosing-section edits MUST preserve `requires`, `audience`, `action`, `actionstage`, `ref` (`TERMINAL-FOLD-LAW`); dropping `requires` refuses!
   - `retire-zombie` / `merge-duplicate` / `tautology-drop` setting `status="spec/void"` MUST strip `requires` (`REQUIRES-ABSENCE`: `void` + `requires` refuses!), while preserving valid canonical `requires` on the live `heir`!
   - `demote-to-design` retaining a non-code norm switches `requires` honestly to `"decision"` or `"specification"` (instead of `"implementation,verification"`).
   - Add explicit negative & positive assertions for `TERMINAL-FOLD-LAW` and `REQUIRES-ABSENCE`!
3. **`TRACK-U-UPGRADE-4.md`:** Require `convert-source` preview/round-trip verification to assert 100% lossless preservation of all `PROP-043` fact attributes (`status`, canonical `requires` order, `action`, `actionstage`, `audience`, `ref`) across Markdown <-> SpecDoc5 XML!
4. **`DESLOP-EVALS-3.md` (`DESLOP-01`):** Assert via `progress-core` in `DESLOP-01` that surviving distilled facts retain canonical `requires`, `spec/void` tombstones omit `requires`, and `check.py` fails if a survivor drops `requires` or a `void` tombstone retains `requires`!

#### Part C — Milestone 4 (`ADOPT-EXTERNAL`) `PROP-043` reversing & migration fact-field checks:
1. **`TRACK-F-EXTERNAL-SDD-1.md` & `-2.md` (OpenSpec / SpecKit):**
   - Reflexion preview (`F-1`) emits proposed `PROP-043` metadata (`status`, canonical `requires`, optional `audience`/`action`/`ref`) for every candidate, distinguishing code-backed functional requirements (`status="spec/done"`, `requires="implementation,verification"`) from constitutional/protocol/decision norms (`status="spec/done"`, `requires="specification"` or `"decision"`, e.g. `.specify/memory/constitution.md`!).
   - Staged fold (`F-2`) validates every emitted native fact through `progress-core` (`FactStatus::parse`, `ArtifactRequirements::parse_csv`, canonical order, never `unclassified`, never `void`+`requires`) before staging/apply, rejecting bare unclassified or malformed facts!
2. **`TRACK-F-EXTERNAL-SDD-3.md`, `-4.md`, `-5.md` (Kiro + OpenAPI/JSON Schema/Protobuf/SQL):**
   - `F-3` (Kiro): behavioral EARS clauses map to `status="spec/done"` + `requires="implementation,verification"`; owner-promoted `.kiro/steering/` norms map to self-carried `requires="decision"` or `"specification"` + `audience`.
   - `F-4` & `F-5` (4 schema extractors + fold): schema boundary candidates emit `status="spec/done"` with owner-selected `requires="specification,implementation,verification"`, `requires="specification,external"` (requiring non-empty `ref`), or `requires="specification"`, validated via `progress-core` before fold!
3. **`TRACK-R-BROWNFIELD-1.md` & `-2.md` (Brownfield reverse-engineering from code/docs/rules):**
   - `R-1` (preview) & `R-2` (promotion): enforce the complete `DESIGN.md` §1.11 mapping and `progress-core` validation on every promoted fact:
     - Code-backed (`CONVERGENCE` or selected `UNDOCUMENTED_CODE`) -> `status="spec/done"` + `requires="implementation,verification"` (advancing to `impl/done` or `test/done` only after real `implements`/`verifies` edges & green witnesses!).
     - Pure non-code decision / convention / agent rule -> `status="spec/done"` + `requires="decision"` or `"specification"` (+ `audience="agent"|"user"|"author"|"dev"`), proving `resolve_terminal` returns `Terminal` at `spec/done` without code!
     - Documentation-only promise -> `requires="documentation"` (`doc/done` self-carried + `audience`).
     - Retired `GHOST_DOC` / resolved `DIVERGENCE` tombstone -> `status="spec/void"` with NO `requires` (`REQUIRES-ABSENCE`).
     - Refuses emitting bare `unclassified` migrated facts or `void` + `requires`!
4. **`MIG-EVALS-1.md` & `-2.md` (`MIG-01..05`):**
   - Require `MIG-01..05` Rust harness + `check.py` grader to verify `progress-core` `PROP-043` fact validity on EVERY promoted/migrated native unit across all 5 cases: exact `status`, non-empty canonical `requires` (both `implementation,verification` on code-backed norms AND self-carried `specification`/`decision` on non-code norms like constitution/decision/steering!), `audience`/`ref` when present, `resolve_terminal` distinction, zero `unclassified` migrated facts, and zero `requires` on `spec/void`!

### Validation Before Finishing
Run `python3 /data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/validate_plan.py` and confirm ZERO M3/M4 errors, zero open-decision words, exact `title == Outcome` parity with `ADOPT-ANTISLOP.entries.json` and `ADOPT-EXTERNAL.entries.json`. Report concise summary!
