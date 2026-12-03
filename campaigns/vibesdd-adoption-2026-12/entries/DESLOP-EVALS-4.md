# DESLOP-EVALS-4

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** The offline DTE case proves replacement before deletion and the full DESLOP suite grades actual evidence.

**Write.** `fixtures/vibesdd-adoption-evals/manifest.toml`, `fixtures/vibesdd-adoption-evals/check.py`, `crates/vibe-cli/tests/vibesdd_deslop_evals.rs`, `fixtures/vibesdd-adoption-evals/DESLOP-03-dte-mock-mirror-replacement/**`, `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`, `vibevm/vibespecs/changes/adopt-deslop-evals-4/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_deslop_evals deslop_suite_grades_every_registered_case && python3 -I fixtures/vibesdd-adoption-evals/check.py --verify-manifest`

**Depends on.** `DESLOP-EVALS-2`

**Read first.** E-1 capture/grade API and manifest; D-2 signed reviews, D-3 real witness.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS`. Status: DESLOP-EVAL-CORPUS becomes impl/done in this entry.

**Decisions already made.**
- Register `DESLOP-03-dte-mock-mirror-replacement` once; preserve all existing DESLOP/MIG rows and their directory/track identities. Use E-1 helpers and grader. Recheck DESLOP-01 and DESLOP-02 after shared dispatcher/manifest changes.

**Tests and steps.**
1. Seed `mock_mirror`, `clone_a`, `clone_b`, `old_retry` for a retired obligation, unaffected control. No replacement → `WF-BEHAVIORAL-WITNESS-MISSING`; checked witness but no review → `WF-SKEPTIC-REQUIRED`; verify old test bytes present in both. Perturb real `>=` to `>` leaving mock unchanged: mirror passes, `equality_guard` fails specifically `deadline equality`. Verify replacement while predecessors still exist, pass again on final image. Review/approve exact bytes; compare failure sets of clone tests, retired obligation reason, untouched control and allowed removals.
2. `deslop_suite_grades_every_registered_case`: compare manifest-selected DESLOP IDs and dispatcher support in BOTH directions, require each normative ID individually (not a suite total); execute and grade every selected case into separate RUN_DIR. Require 01 missing-child/lost-invariant and survivor/tombstone `requires` mutation controls, 02 actual regression/exception and 03 both gate refusals/three witness images. Tamper zero selected tests or substitute prior review, require grader fails. Compare all pre-existing MIG registrations, never dispatch them as DESLOP. `--verify-manifest` checks whole registry. Completion is impossible if dropping 01 registration *or* its dispatch still leaves filter green.

**Completion gate.** Add a real `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS", r = 1)]` on the executing acceptance test. Run all checks above before the host change. In `vibevm/vibespecs/changes/adopt-deslop-evals-4` scaffold `change new`, pin the then-current enclosing `evals` section, preserve every sibling ID and byte, and replace only `<DESLOP-EVAL-CORPUS fact="true" status="spec/done" requires="verification">` with `<DESLOP-EVAL-CORPUS fact="true" status="impl/done" requires="verification">`. Review actual diff and coverage, plan-only, apply and close; verify resulting bytes. Never edit the host XML directly or reuse another entry’s change directory.

**Size and gates.** Baseline existing Write files: vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml: 53; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 150 harness + 80 grader + 205 authored fixtures + 55 fold; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write fixtures/vibesdd-adoption-evals/manifest.toml run one after another.
Entries that write fixtures/vibesdd-adoption-evals/check.py run one after another.
Entries that write crates/vibe-cli/tests/vibesdd_deslop_evals.rs run one after another.
Entries that write vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml run one after another.
