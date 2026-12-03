##subagent-quiet-clause

You are the **Stage E Decomposer** for Milestone 3 **`ADOPT-ANTISLOP`** (`PROP-095`) of campaign `VIBESDD-ADOPTION`.
Follow `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECOMPOSER-BRIEF.md` strictly.

### Canonical Inputs (Read ONLY from `/data/git/vibevm`)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECOMPOSER-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/scout-kernel.json`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`
- Live baseline files in `/data/git/vibevm` (`crates/vibe-cli/src/commands/refactor/mod.rs`, `crates/vibe-publish/src/compat/`, `crates/vibe-requirements/src/change/`, `fixtures/vibesdd-evals/check.py` as reference style ONLY — NEVER modify `fixtures/vibesdd-evals/`!).

### Milestone Scope (`ADOPT-ANTISLOP`, 4 Capabilities, Target ~9–10 Atomic Entries)
Cross-milestone dependencies MUST reference ONLY Milestone 1/2 capability (`group`) IDs (`WF-CORE-MODEL`, `WF-PORTABLE-STORE`, `WF-FRONTIER-ENGINE`, `WF-DIAGNOSE-CLI`, `VIBESDD-1015-PACK`, `AI-NATIVE-ACCEL`, `HOST-WAVE1-BRIDGE`), NEVER guessed entry IDs of other milestones!
**IMMUTABLE SLOT RULE (F0-012):** NEVER modify `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/**` in Milestone 3! The Antigravity/Claude profile and Track D/U recipes are already sealed in `v1.0.15` during Milestone 2; Milestone 3 implements the Rust engine, CLI `slop` verb, CI script, and evals that consume them.

Produce entries across these exact 4 capability (`group`) IDs (entry IDs MUST be `<GROUP-ID>-1`, `<GROUP-ID>-2`, ...):
1. **`SLOP-TELEMETRY-RATCHET`**:
   - Observational Anti-Slop telemetry (`crates/vibe-workflow/src/slop/{mod.rs,spec_smells.rs,code_signals.rs,test_signals.rs,ratchet.rs}`) covering the 7 closed `SpecSmellKind` classes (`implementation-leakage`, `tautology-fluff`, `norm-duplication`, `zombie-spec`, `context-obesity`, `rubber-stamp-edge`, `hollow-verification`), DCE/DSE/DTE proxies, optional `rust-ai-native` accelerator feed, explicit denominators & `unknown`, and zero kernel verdicts.
   - `AutoControlMode` (`advisory` [default, exit `0`] | `enforce-ratchet` comparing against tracked **`vibevm/slop-ratchet.json`** — NOT `.vibe/` — rejecting self-raised ceilings and returning `WF-PREREQUISITE-MISSING` on absent baseline), `vibe workflow slop` CLI wiring (`crates/vibe-cli/src/commands/workflow/slop.rs`), and ready CI script **`tools/vibe-slop-check.sh`** invoking `vibe workflow slop --auto-control enforce-ratchet`.
2. **`SLOP-TRACK-D-ENGINE`**:
   - Bounded-cohort `Track D` (`deslop`) engine (`crates/vibe-workflow/src/tracks/deslop.rs`) covering **DCE** (Dead Code Elimination), **DSE** (Dead Spec Elimination), and **DTE** (Dead Test Elimination) with all 7 closed `CandidateDisposition` values (`defer-unchanged` included).
   - **F0-026 Cohort Expansion:** before classification/approval, expand effect set from actual fold/cleanup diffs so parent `remove` adds EVERY disappearing live descendant/verifier to the reviewed cohort (under all control levels including `yolo`).
   - Diff-impact Cold Skeptic packet generator (context-free standalone packet, fresh independent agent OR explicit human owner review, never same-session self-certification, consuming sealed Antigravity/Claude profile).
   - **F0-009 & F0-015 & F0-023:** Independent pre-fold behavioral counterexample witness records run in disposable isolated copies (strictly separate from untouched `PROP-087` `change review --with-coverage`), bound into canonical `effect_manifest.json` + detached `receipt.json`; `Retext` preferred for prose cleanup; `spec/void` + `heir` + explicit local `#[spec]`/`scope!` edge migration in same reviewed change; separate spec-fold and cleanup diffs; `registry check-compat` unavailable/refused handling on project-only hosts; inline `<FACT>` enclosing-section discipline.
3. **`TRACK-U-UPGRADE`**:
   - Compositional `Track U` (`upgrade`) planner (`crates/vibe-workflow/src/tracks/upgrade.rs`) composing `vibe update`, `PROP-044` per-file manifest migrations, `PROP-051` bounded **`convert-source <explicit paths>`** (NEVER `convert-spec-src` for single-file authorization; inspecting IR/byte-loss classification before write), idempotent `vibe skill install`, and semantic workflow steps without inferring `epoch` from semver, plus interruption/partial-replay/refusal tests.
4. **`DESLOP-EVALS`**:
   - Separate versioned offline eval suite under **`fixtures/vibesdd-adoption-evals/`** (`manifest.toml`, `check.py`, `DESLOP-01-spec-distillation-and-dse`, `DESLOP-02-code-dce-with-control`, `DESLOP-03-dte-mock-mirror-replacement`) + Rust harness `crates/vibe-cli/tests/vibesdd_deslop_evals.rs`. Note `manifest.toml` and `check.py` as shared files (serialized with M4's additive `MIG-01..05` registration) and NEVER touch `fixtures/vibesdd-evals/`.

### Spec Fact Coverage (All 7 `PROP-095` Facts MUST Have an Exact `impl/done` Flip Entry)
- `SLOP-OBSERVATIONAL-TELEMETRY`
- `SLOP-AUTO-CONTROL`
- `SLOP-TRINITY-DCE-DSE-DTE`
- `SLOP-COLD-SKEPTIC`
- `SLOP-BEHAVIORAL-WITNESS-AND-FOLD`
- `TRACK-U-COMPOSITIONAL-UPGRADE`
- `DESLOP-EVAL-CORPUS`

### Outputs
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/<ENTRY-ID>.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-ANTISLOP.entries.json`
Save as you go, verify zero open-decision words, exact `title == Outcome`, shared-file serialization lines, and report concise summary.
