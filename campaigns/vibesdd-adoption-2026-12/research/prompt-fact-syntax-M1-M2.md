##subagent-quiet-clause

You are updating **Milestone 1 (`ADOPT-WORKFLOW`) and Milestone 2 (`ADOPT-HOST-NEON`)** entries of `VIBESDD-ADOPTION` to enforce the Owner's `PROP-043` fact-syntax & `requires="..."` directive.
Read ONLY from `/data/git/vibevm` (NEVER from your own worktree). Never edit Rust code, specs (`PROP-093..096` are already updated!), or `plan.toml`.

### Required Inputs to Read First (from `/data/git/vibevm`)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md` (§1.11 and §2)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md` (latest entry)
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml`
- Affected entries under `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/`:
  - `WF-CORE-MODEL-1.md`
  - `WF-PORTABLE-STORE-5.md`
  - `WF-FRONTIER-ENGINE-5.md`
  - `WF-DIAGNOSE-CLI-1.md`
  - `WF-DIAGNOSE-CLI-3.md`
  - `NEON-WORKING-RULES-2.md`
  - `VIBESDD-1015-PACK-2.md`
  - `VIBESDD-1015-PACK-3.md`
  - `AI-NATIVE-ACCEL-2.md`
  - `HOST-WAVE1-BRIDGE-4.md`
  - `HOST-WAVE1-BRIDGE-6.md`

### Exact Surgical Updates to Make (Preserve `title == Outcome`, `Write`, `Check`, serialization footers, and <= 500 line budgets!)
1. **`WF-CORE-MODEL-1.md`:** Add `progress-core` to the permitted lower dependencies of `crates/vibe-workflow/Cargo.toml` (matching `PROP-093#WF-CRATE-LAYERING` and `DESIGN.md` §2) so all tracks validate `PROP-043` `FactStatus`, `ArtifactRequirements`, and `resolve_terminal` directly through `progress-core`. Add a test assertion in `WF-CORE-MODEL-1` verifying `progress-core` is an allowed normal dependency while `vibe-cli`/`vibe-mcp` remain forbidden.
2. **`WF-DIAGNOSE-CLI-1.md`:**
   - Extend domain diagnosis for native `L5`–`L7` domains to report observational `PROP-043` fact-terminality counts (`classified`, `terminal`, `pending`, `unclassified`, `void`, and invalid `requires`-on-`void` syntax findings) via `progress-core`, and assert those counts in the named `diagnose` test!
   - Update the literal status flip for `WF-CONSUMER-DIAGNOSE` to preserve `requires="implementation,verification"` byte-for-byte (`<WF-CONSUMER-DIAGNOSE fact="true" status="spec/done" requires="implementation,verification">` -> `<WF-CONSUMER-DIAGNOSE fact="true" status="impl/done" requires="implementation,verification">`) per `PROP-043#TERMINAL-FOLD-LAW`!
3. **`WF-PORTABLE-STORE-5.md`, `WF-FRONTIER-ENGINE-5.md`, `WF-DIAGNOSE-CLI-3.md`, `AI-NATIVE-ACCEL-2.md`, `HOST-WAVE1-BRIDGE-6.md`, `VIBESDD-1015-PACK-3.md`:** Ensure every status-flip instruction explicitly notes preserving the exact `requires="..."` attribute already on that fact in `PROP-093` / `PROP-094` (`requires="implementation,verification"` for code facts, `requires="specification,verification"` for `VIBESDD-1015-SURFACE`) per `PROP-043#TERMINAL-FOLD-LAW`!
4. **`NEON-WORKING-RULES-2.md`:** Update step 5's literal tag flip from `<NEON-WORKING-RULES-1014 fact="true" status="spec/done">` -> `<NEON-WORKING-RULES-1014 fact="true" status="impl/done">` to `<NEON-WORKING-RULES-1014 fact="true" status="spec/done" requires="specification,verification">` -> `<NEON-WORKING-RULES-1014 fact="true" status="impl/done" requires="specification,verification">`!
5. **`VIBESDD-1015-PACK-2.md`:** Require the sealed `vibe-workflow-driver` recipes (`bridge`, `upgrade`, `deslop`, `import`, `adopt`) to include the canonical `PROP-043` fact-syntax & `requires` classification table from `DESIGN.md` §1.11 (code-backed `implementation,verification` vs self-carried `specification`/`decision`/`research`/`plan`/`disposition`/`documentation`, canonical `ArtifactKind` order, preserving `requires`/`audience`/`action` on folds, forbidding `requires` on `*/void`), and assert presence in the sealed recipe test!
6. **`HOST-WAVE1-BRIDGE-4.md`:** Require `Track V` pinned-fold validation to enforce `PROP-043#TERMINAL-FOLD-LAW` (rejecting any fold that silently drops `requires`, `audience`, `action`, `actionstage`, or `ref` on an inline or section fact, or puts `requires` on `*/void`) and to support explicitly classifying an `unclassified` legacy fact in scope with a `progress-core`-validated canonical `requires` set; add negative & positive assertions in the named `Track V` test!

### Validation Before Finishing
Run `python3 /data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/validate_plan.py` and confirm zero M1/M2 errors, zero open-decision words, exact `title == Outcome` parity with `ADOPT-WORKFLOW.entries.json` and `ADOPT-HOST-NEON.entries.json`. Report concise summary!
