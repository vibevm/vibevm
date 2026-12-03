# TRACK-U-UPGRADE-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** The upgrade planner returns ordered verified-effect boundaries for one selected consumer without modifying it.

**Write.** `crates/vibe-workflow/src/tracks/mod.rs`, `crates/vibe-workflow/src/tracks/upgrade.rs`, `crates/vibe-workflow/src/frontier.rs`, `crates/vibe-workflow/src/frontier/tests.rs`, `crates/vibe-cli/tests/workflow_cli.rs`, `crates/vibe-cli/src/commands/workflow/upgrade.rs`, `crates/vibe-cli/src/commands/workflow/mod.rs`, `crates/vibe-cli/tests/workflow_upgrade_plan.rs`, `crates/vibe-workflow/src/frontier/recipe.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_upgrade_plan upgrade_plan_keeps_file_authority_separate_from_release && bash tools/cargo-test-ran.sh -p vibe-workflow --lib frontier::tests::frontier_uses_observations_and_halts -- --exact && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_cli workflow_cli_contract -- --exact`

**Depends on.** `SLOP-TRACK-D-ENGINE-5`, `WF-FRONTIER-ENGINE`, `WF-PORTABLE-STORE`, `VIBESDD-1015-PACK`, `HOST-WAVE1-BRIDGE`

**Read first.** `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` — TRACK-U-COMPOSITIONAL-UPGRADE; `crates/vibe-cli/src/commands/refactor/mod.rs` — PlanMigrationArgs, MigrationOperationArgs, ConversionArgs and run_convert_source; `crates/vibe-workflow/src/frontier.rs` — track dispatch; `crates/vibe-workflow/src/tracks/bridge.rs` — plan-only prompt composition. `commands/update.rs`, `cli/pkg.rs::UpdateArgs`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE`.

**Decisions already made.**
- `plan_upgrade(local,input)` is read-only on a selected consumer; record coordinate, constraint, exact current lock and explicitly selected target; no semver-implied epoch, conversion or process. `UpgradeEffect {id,kind,owned_inputs,prerequisites,argv,stdin_json,expected_changes,verify,recovery}`. Sort within phase by coordinate/path. Order: separate authored constraint proposal, update-lock, migrate-manifest, convert-file, install-skill, semantic-fold. No global rollback/publication; no automatic range bump or lock/slot edits. U-4 supplies bounded adapters for optional conversion/projection; unavailable proof halts before issue.

**Tests and steps.**
1. Activate sealed upgrade recipe in existing start/next. Replace only upgrade's unsupported assertions in M1 CLI/frontier tests, leaving import/adopt and previously activated tracks intact. Refuse missing lock/target. Out-of-range target → separate authorized proposal, then recompute. In-range: scoped `vibe update <group>/<name>` (not `@version`, never `--all`) in isolated disposable copy with exact lock, constraints, selected immutable offline registry snapshot and settings. Read real resolved lock + rematerialized slot content hashes. If selected target differs, issue no live update. Bind registry/input digest, resolution and allowed transitive changes to plan; require same immutable sources and recompute preconditions before issuing/executing. Verify actual postcondition before ACK, including untouched unrelated slots.
2. Test `^1.0.14`, installed 1.0.14, selected 1.0.15: when offline registry offers 1.0.16 the preflight resolves that version and refuses without effects. Positive immutable registry omits 1.0.16; assert actual 1.0.15 slot and lock; exact =1.0.14 range emits proposal only. Isolated settings/cache, owned tree unchanged by planning. Never select by versions alone if source bytes changed.
3. Per manifest issue `refactor plan-migration` via stdin with actual before text, explicit source_profile/target_profile/recipe; keep needs_input, refused, no_op distinct. Only planned result schedules migration-operation with approved request and IDs; reacquire independent local grants. Keep semantic adoption/promise/process separate, with candidate-bound architectural gate and pinned fold.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 250 planner/transport + 225 tests; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/mod.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/upgrade.rs run one after another.
Entries that write crates/vibe-workflow/src/frontier.rs run one after another.
Entries that write crates/vibe-workflow/src/frontier/tests.rs run one after another.
Entries that write crates/vibe-cli/tests/workflow_cli.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/upgrade.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/mod.rs run one after another.
Entries that write crates/vibe-cli/tests/workflow_upgrade_plan.rs run one after another.
Entries that write crates/vibe-workflow/src/frontier/recipe.rs run one after another.
