# SLOP-TRACK-D-ENGINE-3

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** Destructive Track D instructions are withheld unless a surviving named witness distinguishes the intended behavior from a real counterexample.

**Write.** `crates/vibe-workflow/src/tracks/deslop.rs`, `crates/vibe-workflow/src/tracks/deslop/witness.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib isolated_witness_rejects_build_failure_and_mock_only_green`

**Depends on.** `SLOP-TRACK-D-ENGINE-1`, `WF-PORTABLE-STORE`

**Read first.** `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` — SLOP-BEHAVIORAL-WITNESS-AND-FOLD; `crates/vibe-workflow/src/tracks/deslop.rs` — bounded obligation inventory; `crates/vibe-workflow/src/portable.rs` — safe evidence storage. M1 held local store.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD`.

**Decisions already made.**
- `check_witness(&LocalRunContext,&HeldDeslopEffect,&Obligation,&WitnessSelection)` returns a fresh `WitnessRecord` or `WF-BEHAVIORAL-WITNESS-MISSING`. Local context supplies held consumer/store, trusted runner/executable resolver and acceptable test selector; a portable record supplies none of these. Derive intended, perturbed and exact fold+cleanup images from independently loaded material; verify original test bytes, input, expected observation and deliberate perturbation from reviewed bytes. Only local runs or a separately authenticated local attestation of these exact runs confer trust. Never accept `checked_by`, precomputed output hashes, sidecar shell or supplied executables as authority.
- Use three fresh no-follow disposable copies, separate build outputs, no writable links/live credentials or network. Run fixed trusted command/argv and capture per obligation the material, candidate, selected test and perturbation hashes, stdout/stderr bytes and digests, exit, count, actual test/assertion/input/observation. Predecessor still present during intended and counterexample runs. Final image is loaded from proposed cleanup, not restored intended bytes. No synthetic kernel coverage.

**Tests and steps.**
1. Run in production verification path before destructive release: same named test passes on intended and final bytes; fails on perturbed behavior for expected assertion. Build failure, generic red/green, mock-only green, disabled/zero selected, wrong failure, absent surviving verifier fail closed.
2. `isolated_witness_rejects_build_failure_and_mock_only_green`: trusted local `rustc --test`, test `boundary --exact`, `expired(now,deadline) = now >= deadline`, `assert!(expired(7,7), "deadline equality")`. Perturb to `>` with unchanged test. First finish with actual approved cleanup; then break equality *only* in final cleanup with good first two runs. Submit self-consistent forged record with recomputed hashes and green final claim: still refuse on local rerun. Check live bytes unchanged.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 260 runner + 195 tests; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/deslop.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop/witness.rs run one after another.
