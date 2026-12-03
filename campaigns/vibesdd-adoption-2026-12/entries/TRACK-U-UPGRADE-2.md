# TRACK-U-UPGRADE-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate items by symbol rather than line number.

**Outcome.** A resumed upgrade validates the durable prefix and recovers only the locally granted manifest operation.

**Write.** `crates/vibe-workflow/src/tracks/upgrade.rs`, `crates/vibe-workflow/src/tracks/upgrade/replay.rs`, `crates/vibe-cli/tests/vibesdd_upgrade_replay.rs`, `crates/vibe-cli/tests/upgrade_support/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_upgrade_replay upgrade_replay_validates_local_prefix`

**Depends on.** `TRACK-U-UPGRADE-4`, `WF-FRONTIER-ENGINE`

**Read first.** `vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml` — TRACK-U-COMPOSITIONAL-UPGRADE; `crates/vibe-cli/src/commands/refactor/mod.rs` — machine_entry, MigrationOperationArgs and ConvertSourceArgs; `crates/vibe-workflow/src/tracks/upgrade.rs` — UpgradeEffect list and plan_upgrade; `crates/vibe-workflow/src/portable.rs` — evidence subject_revision; `crates/vibe-workflow/src/frontier.rs` — idempotent acknowledgement. `migration_operation.rs::apply_inspect_restore_terminal_replay_preserve_reader_bytes_and_mode`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE`.

**Decisions already made.**
- `resume_upgrade(&LocalConsumerContext,&GrantedRecoveryStore,plan,receipts)` uses held selected root, independent local authority, exact approved request/operation/intent IDs and current bytes. No local grant exported or derived from request strings. Validate contiguous ordered prefix, original bound preimages, per-path digest chains (including null for absence) and authenticated local postcondition records. For overlaps, later preimage must equal previous postimage; compare filesystem only to the LAST verified image per path. Re-acquire root, target-relative and store before inspect/recover; imported claims alone never skip an effect. Old last receipt with drift → `WF-STALE-APPROVAL`.

**Tests and steps.**
1. Persist one verified effect at a time; replay returns verified prefix, refusing/next effect, unexecuted suffix and actual recovery state. Issued is not applied. U-1 verifies lock/materialization, actual migration report and target bytes, U-4 projection/conversion and separate semantic-fold postconditions; never roll back other effects. Test two legitimate effects on one path (including later removal), stale terminal bytes, invalid broken chain, missing then reacquired grants.
2. New shared CLI fixture helper for U-3: isolated temp roots, settings, offline registry and external recovery store; run absolute built binary with captured argv/stdin/exit/reports and owned path snapshots. In separately owned nested manifest, use byte-exact `migration_plan.rs::BEFORE` and constants `LEGACY_ABSENT`, `CURRENT_ABSENT`, `SNAPSHOT_TO_COPY`; expected bytes replace only quoted `"snapshot"` with `"copy"`. Root for `update` stays a valid modern consumer. Assert real planned non-no-op with exact before/after content IDs.
3. `upgrade_replay_validates_local_prefix`: after update only, actual inspect on unused migration store returns `refused/journal_invalid`, exit 1 with unchanged tree; do not recover nonexistent state. Separately reproduce `migration_operation.rs::apply_inspect_restore_terminal_replay_preserve_reader_bytes_and_mode` using a real apply and its actual intent ID. Block the restore stage with a test-owned occupant after apply; attempted restore leaves actual journal Restoring. Fresh child inspect → pending, exit 2, same intent; wrong grants/request/intent refuse and keep suffix untouched. Remove only the test-owned obstacle; real recover restore returns exact original bytes, terminal repeat no_op. Never claim restored-before equals completed upgrade; require new authorized migration operation before suffix.

**Size and gates.** Baseline existing Write files: none; other paths absent. Recount prerequisite-created modules. Budget (authored lines including tests, fixtures and fold scaffold): 155 replay + 135 helpers + 190 tests; hard limit 500 changed authored lines and 600 physical lines per Rust file. Only machine-sealed recordings excluded. Use exact spec URI(s) above for scope and implementation edges, doctests for public lib.rs items, spec-linked errors, no domain unwrap/expect; cargo fmt, clippy -D warnings and no new conform findings. Lead owns specmap regeneration.

**Not in this entry.** No direct baseline edits, sealed-package changes, legacy eval regeneration or unrelated commands.

Entries that write crates/vibe-workflow/src/tracks/upgrade.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/upgrade/replay.rs run one after another.
Entries that write crates/vibe-cli/tests/vibesdd_upgrade_replay.rs run one after another.
Entries that write crates/vibe-cli/tests/upgrade_support/mod.rs run one after another.
