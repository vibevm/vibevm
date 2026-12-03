# SLOP-TRACK-D-ENGINE-5

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** Track D releases only the pinned fold and cleanup bytes covered by the verified witnesses, independent review and detached approval.

**Write.** `crates/vibe-workflow/src/tracks/deslop.rs`, `crates/vibe-workflow/src/tracks/deslop/release.rs`, `crates/vibe-workflow/src/decision.rs`, `crates/vibe-workflow/src/frontier.rs`, `crates/vibe-cli/src/commands/workflow/deslop.rs`, `crates/vibe-cli/src/commands/workflow/mod.rs`, `crates/vibe-workflow/tests/effect_digest_and_gate_matrix.rs`, `crates/vibe-cli/tests/workflow_deslop_release.rs`, `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`, `vibevm/vibespecs/changes/adopt-slop-track-d-engine-5/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_deslop_release deslop_managed_apply_rechecks_held_material && bash tools/cargo-test-ran.sh -p vibe-workflow --test effect_digest_and_gate_matrix effect_digest_and_gate_matrix -- --exact && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_deslop_fold deslop_fold_inventory_and_offline_compat && bash tools/cargo-test-ran.sh -p vibe-workflow --lib isolated_witness_rejects_build_failure_and_mock_only_green && bash tools/cargo-test-ran.sh -p vibe-workflow --test deslop_readers sealed_readers_grade_each_answer`

**Depends on.** `SLOP-TRACK-D-ENGINE-7`, `SLOP-TRACK-D-ENGINE-4`, `WF-FRONTIER-ENGINE`

**Read first.** `crates/vibe-workflow/src/decision.rs::Receipt`, `decision.rs::EffectManifest`; `crates/vibe-cli/src/commands/change/apply.rs`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD`. Status: SLOP-BEHAVIORAL-WITNESS-AND-FOLD becomes impl/done in this entry.

**Decisions already made.**
- Use exactly M1 `EffectManifest::canonical_bytes`/`digest` and detached `Receipt`, not a second hash protocol. Extend the canonical producer with optional `deslop_diffs:{fold:ArtifactDigest,cleanup:ArtifactDigest}` omitting the field for non-D manifests (preserve golden bytes); require both named references for D, even an empty diff. M1 fold/cleanup arrays bind destination/pre/post; tests, witnesses and skeptic arrays cover held bytes. Include signed Skeptic response/provenance and sealed reader result/key release as typed digest artifacts; owner approval is NOT in manifest. Detached receipt binds its actor/proof to manifest digest; base_revision and step_id are indirectly bound by the unique verified canonical manifest. Compare both to local outstanding step/base before use. Imported automatic or human receipt cannot authorize without local authenticated proof.

**Tests and steps.**
1. Add M1 producer golden/round-trip tests: swapped raw diff roles (even if resulting files equal), changed base/step, goal/destination, selected tests, witness, skeptic/reader bytes all invalidate receipt; ordinary manifest/receipt bytes unchanged. No reviewer identity taken from a gate receipt. Strict/default require independent explicit human approval; yolo records `AutoYolo` only and never bypasses cohort, witness, review or reader loss.
2. Perform final release through `release_deslop(local,effect,receipt)` and a separate managed execution boundary in the CLI workflow adapter using the existing acknowledged next step, not a new verb. Only explicit ACK of the issued apply step with the current `--issued-generation` requests managed execution. Preserve M1 CAS/idempotent replay: inspect actual native outcomes on restart, never blindly reapply an already published prefix. Reopen held consumer, verify pinned predecessor/area, recompute manifest immediately before prompt and again after ACK but BEFORE first managed write. Run review + plan-only, gate then call native pinned apply on the exact held inputs, apply bounded cleanup with preimage checks, inspect and close; verify postimages before marking complete. On interruption report partial effects; no claimed cross-file atomicity. Ordinary `change apply` is outside workflow control; preexisting external edits are reported, not retroactively prevented.
3. Real temp consumer: issue prompt, edit either diff or test bytes at unchanged HEAD, ACK managed apply → `WF-STALE-APPROVAL`, no managed write. External unrelated write → observed `WF-WRITE-AREA-VIOLATION`, leave external bytes alone. Positive strict/guarded/yolo cases check actual postimages, edge moves, unaffected sibling and detached provenance; repeat D-4 offline comparison, D-3 actual witness and D-7 blind reader checks before fold. Missing witness/review under yolo refuses.

4. Reuse D-4’s `progress-core` fold check before staging and repeat it on the held, approved bytes immediately before managed apply. Exercise `TERMINAL-FOLD-LAW` on a `Retext` and its enclosing-section sibling: matching `status`, `requires`, `audience`, `action`, `actionstage`, `ref` passes; a missing `requires` refuses with no writes. For retire-zombie/merge-duplicate/tautology-drop assert `REQUIRES-ABSENCE`: `spec/void` without `requires` passes, any retained `requires` refuses; check the live heir’s canonical requirements in the applied bytes. Verify a surviving `demote-to-design` norm switches from code requirements to `decision` or `specification`. A receipt never overrides invalid fact fields; distinguish invalid initial material from post-approval drift.

**Completion gate.** Add a real `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD", r = 1)]` on the executing acceptance test. Run all checks above before the host change. In `vibevm/vibespecs/changes/adopt-slop-track-d-engine-5` scaffold `change new`, pin the then-current enclosing `review` section, preserve every sibling ID and byte, and replace only `<SLOP-BEHAVIORAL-WITNESS-AND-FOLD fact="true" status="spec/done" requires="implementation,verification">` with `<SLOP-BEHAVIORAL-WITNESS-AND-FOLD fact="true" status="impl/done" requires="implementation,verification">`. Review actual diff and coverage, plan-only, apply and close; verify resulting bytes. Never edit the host XML directly or reuse another entry’s change directory.

**Size and gates.** Baseline existing Write files: vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml: 53; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 185 release and wiring + 60 wire/goldens + 195 tests + 55 fold; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/deslop.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/deslop/release.rs run one after another.
Entries that write crates/vibe-workflow/src/decision.rs run one after another.
Entries that write crates/vibe-workflow/src/frontier.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/deslop.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/mod.rs run one after another.
Entries that write crates/vibe-workflow/tests/effect_digest_and_gate_matrix.rs run one after another.
Entries that write crates/vibe-cli/tests/workflow_deslop_release.rs run one after another.
Entries that write vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml run one after another.
