# SLOP-TRACK-D-ENGINE-6

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** Each optimization pass retains distinct behavior and defers unresolved losses.

**Write.** `crates/vibe-workflow/src/tracks/deslop.rs`, `crates/vibe-workflow/src/tracks/deslop/predicates.rs`, `crates/vibe-workflow/src/tracks/deslop/predicate_tests.rs`, `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`, `vibevm/vibespecs/changes/adopt-slop-track-d-engine-6/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib deslop_pass_predicates && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_deslop_cohort parent_removal_expands_live_losses_before_any_control_gate`

**Depends on.** `SLOP-TRACK-D-ENGINE-3`

**Read first.** `tracks/deslop/material.rs` and `witness.rs`; PROP-095 `distill`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE`. Status: SLOP-TRINITY-DCE-DSE-DTE becomes impl/done in this entry.

**Decisions already made.**
- Classify M1 `OptimizationPass` and all seven `CandidateDisposition` values using D-1 material inventory and D-3 actual observations. Classification changes no files. Persist reasons/competing evidence to the portable generation; no semantic conclusion from counts or identical-looking bodies.

**Tests and steps.**
1. `deslop_pass_predicates` runs the real classifier on held source, sidecar and named probe outputs, not enum round trips. DCE: trace public, config and dynamically registered entry paths. Compare value, error and side-effect log for a removable forwarder against survivor including equality; a dynamically reached near-twin writes an extra event → retain, unknown indirect call → defer. Assert real call traces and counts, not author booleans.
2. DSE: enumerate obligations, exceptions, incoming local edges, descendants and inline facts. Merge only with live heir preserving each obligation and witness; public address needs a tombstone; unaddressed unpublished draft can retire with reason. Drop equality or omit an old verifier → defer independently of scope/control. External consumers remain unknown.
3. DTE: run real clone tests against same inputs, expected observations and perturbations, compare failure sets; equality-distinguishing near-clone stays. Mutate behavior behind unchanged mock: mirror passes, replacement fails for the named reason; require surviving replacement before retirement. Preserve justified platform-specific skip; unknown skip/reachability, a disabled only test, or orphan with surviving obligation defers. Distinguish genuinely retired orphan with reason. Assert evidence files and original bytes for each arm.
4. Check every disposition effect: essential-contract retains, merge-duplicate names survivor/heir, demote-to-design preserves normative successor, retire-zombie needs evidence, tautology-drop needs non-distinguishing statement, drift-conflict opens architectural owner gate, defer-unchanged cannot clean. Repeat D-1 missing-inline and old-verifier controls before the trinity fold.

5. In `deslop_pass_predicates` validate the projected facts with `progress-core` before marking any disposition eligible for staging/apply. Pair a legal same-URI `Retext` and enclosing-section edit with versions that drop `requires`: only the former preserve `status`, canonical `requires`, `audience`, `action`, `actionstage`, `ref` under `TERMINAL-FOLD-LAW`. For `retire-zombie`, `merge-duplicate`, `tautology-drop`, assert `REQUIRES-ABSENCE` on each `spec/void` tombstone: omitting `requires` passes, retaining it refuses; a live heir keeps its own canonical requirements. For `demote-to-design`, reject the old `implementation,verification` on a surviving non-code norm; accept `requires="decision"` or `requires="specification"` according to the retained obligation. No eligibility or mutation on an invalid projection.

**Completion gate.** Add a real `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE", r = 1)]` on the executing acceptance test. Run all checks above before the host change. In `vibevm/vibespecs/changes/adopt-slop-track-d-engine-6` scaffold `change new`, pin the then-current enclosing `distill` section, preserve every sibling ID and byte, and replace only `<SLOP-TRINITY-DCE-DSE-DTE fact="true" status="spec/done" requires="implementation,verification">` with `<SLOP-TRINITY-DCE-DSE-DTE fact="true" status="impl/done" requires="implementation,verification">`. Review actual diff and coverage, plan-only, apply and close; verify resulting bytes. Never edit the host XML directly or reuse another entry’s change directory.

**Size and gates.** Baseline existing Write files: vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml: 53; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 205 predicates + 235 probes + 50 fold; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/deslop.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop/predicates.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop/predicate_tests.rs run one after another.
Entries that write vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml run one after another.
