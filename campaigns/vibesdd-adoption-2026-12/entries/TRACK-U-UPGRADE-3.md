# TRACK-U-UPGRADE-3

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** A resumed upgrade verifies its completed prefix and finishes with the same consumer bytes as an uninterrupted run.

**Write.** `crates/vibe-cli/tests/vibesdd_upgrade.rs`, `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`, `vibevm/vibespecs/changes/adopt-track-u-upgrade-3/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_upgrade interrupted_upgrade_matches_uninterrupted_and_stops_at_refusal && bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_upgrade_replay upgrade_replay_validates_local_prefix && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_upgrade_preview upgrade_preview_binds_bytes_and_skill_projection`

**Depends on.** `TRACK-U-UPGRADE-2`

**Read first.** U-2 `tests/upgrade_support/mod.rs`; U-4 bounded adapters.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE`. Status: TRACK-U-COMPOSITIONAL-UPGRADE becomes impl/done in this entry.

**Decisions already made.**
- Reuse U-2 shared local fixture (not copied per test) and U-4 projection checks. Seed offline registry releases 1.0.14 and 1.0.15, modern consumer root, distinct owned legacy manifest, supported selected skill+agent, convertible TIMEOUT.xml and HISTORICAL.xml sentinel. Compare authored, lock, materialization and supported project projection bytes using portable relative paths; volatile run metadata is evidence outside consumer comparisons, not a license to mask product differences.

**Tests and steps.**
1. `interrupted_upgrade_matches_uninterrupted_and_stops_at_refusal`: run built CLI end to end on two isolated consumers. In first complete scoped update, registered migration, bounded conversion, selected project skill and separately approved semantic step. In second stop after verified update then restart: absent store inspect is not migration recovery. Resume without re-running update; validate identical final consumer bytes, one verified update per run, actual changed legacy manifest, matching converted bytes and second skill install idempotence. Check historical neighbor after each effect. Re-run U-2 real pending journal inspection/recovery and U-4 loss/refusal checks as acceptance prerequisites.
2. In third consumer after verified update request `unsupported-upgrade-r1`; assert refused, unchanged manifest, named last verified effect, later conversion/skill/semantic commands not issued and bytes unchanged. Recheck lock postcondition. No success from exit alone.

**Completion gate.** Add a real `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE", r = 1)]` on the executing acceptance test. Run all checks above before the host change. In `vibevm/vibespecs/changes/adopt-track-u-upgrade-3` scaffold `change new`, pin the then-current enclosing `upgrade` section, preserve every sibling ID and byte, and replace only `<TRACK-U-COMPOSITIONAL-UPGRADE fact="true" status="spec/done" requires="implementation,verification">` with `<TRACK-U-COMPOSITIONAL-UPGRADE fact="true" status="impl/done" requires="implementation,verification">`. Review actual diff and coverage, plan-only, apply and close; verify resulting bytes. Never edit the host XML directly or reuse another entry’s change directory.

**Size and gates.** Baseline existing Write files: vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml: 53; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 230 integration + 140 authored consumer + 55 fold; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-cli/tests/vibesdd_upgrade.rs run one after another.
Entries that write vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml run one after another.
