# VSDD-INSPECTORS-S3-COMPAT-9

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The publish facade exposes the comparison and allows only an explicit breaking-classification waiver across release transports.

**Write.** `crates/vibe-cli/src/commands/registry/publish.rs`, `crates/vibe-cli/src/commands/registry/publish/layout.rs`, `crates/vibe-cli/src/commands/registry/publish/anchor_output.rs`, `crates/vibe-cli/tests/publish_anchor_gate.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `crates/vibe-cli/tests/cli_registry_publish_dry_run.rs`, `crates/vibe-cli/tests/cli_workspace_publish.rs`, `crates/vibe-cli/src/cli/registry/publish.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test publish_anchor_gate publish_flag_waives_rows_not_lookup && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_registry_publish_dry_run && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_workspace_publish publish_direct_repo_url`

**Depends on.** `VSDD-INSPECTORS-S3-COMPAT-5`, `VSDD-INSPECTORS-S3-COMPAT-6`, `VSDD-INSPECTORS-S3-COMPAT-7`, `VSDD-INSPECTORS-S3-COMPAT-8`, `VSDD-FOUNDATION-PREP`, `VSDD-INSPECTORS-S2-TREE-3`, `VSDD-INSPECTORS-S1-WHERE-7`, `VSDD-INSPECTORS-S3-COMPAT-10`

**Read first.**
- `crates/vibe-cli/src/commands/registry/publish.rs`: PublishReport, DirectPublishReport, run_publish and run_publish_direct.
- `crates/vibe-cli/src/commands/registry/publish/layout.rs`: RegistryLayoutPublishReport output.
- `crates/vibe-cli/src/commands/registry/publish/spot.rs`: Spot policy wiring.
- `crates/vibe-cli/src/cli/registry/publish.rs`: allow_breaking_anchors.
- `crates/vibe-publish/src/orchestrator.rs`: detailed controlled publisher.
- `crates/vibe-publish/src/layout_publish.rs`: publish_with_anchor_policy.
- `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`: COMPAT-PUBLISH-GATE.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#INSPECTORS-ARE-READ-ONLY`, `spec://org.vibevm.core/vibevm/common/PROP-089#INSPECTORS-ARE-NOT-VERDICTS`, `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE`. Status: `COMPAT-PUBLISH-GATE`, `INSPECTORS-ARE-READ-ONLY`, `INSPECTORS-ARE-NOT-VERDICTS` become impl/done in this entry.

**Decisions already made.**
- Top-level Publish and nested RegistrySubcommand::Publish share RegistryPublishArgs. On success with prior add `anchor_compat` to the publish object, no new field on first release. On breaking refusal exit 1 and print the comparison; on lookup refusal only error. No wrapping reported errors as an absent release.
- Baseline wc -l in Write order: 521, 142, new, new, 47, 86, 729, 74. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Thread shared flag to both direct/host detailed publisher calls; layout::run already uses the detailed publisher and typed field from COMPAT-10. In anchor_output centralize CLI translation of typed refusal/completed report. Keep pre-existing effects/credential redaction; never execute post hooks after refusal. Append text report to normal successful output. Use COMPAT-10’s typed layout output unchanged; route breaking refusal and text through anchor_output.
2. Update RegistryPublishArgs dry-run help and legacy tests: preview requires an authoritative read-only lookup but never creates, pushes or sends. A hosted no-token branch may only proceed with an allowed read-only lookup that establishes presence/absence; the direct creator fallback is not proof of absence. If lookup is unavailable, refuse with replay-target-not-found even on preview, never unchecked success. Test with network denied and credentials isolated; replace invalid direct-URL success fixtures with a local bare remote for success and an inaccessible target for refusal. Preserve credential-redaction tests for both text and JSON: assert the sentinel secret appears on neither stream and no remote mutation occurs. Exercise both command spellings. Verify first release, compatible tombstone and breaking/bypass paths; a lookup failure is non-waivable and leaves target unchanged.
3. In `publish_flag_waives_rows_not_lookup` use this fixture:
~~~~text
publish --help
registry publish --help
publish <fixture-source> --repo-url <missing-local-url> --allow-breaking-anchors
~~~~
UserScratch plus temporary direct bare Git repo and Localdir registry. Both help surfaces contain --allow-breaking-anchors; test source/registry fixture handles real candidate args. Removing Old prints completed report and refuses prior to publication, explicit flag permits classified break; substitute the actual source path and an absent file:// target; assert replay-target-not-found, no anchor_compat/comparison on either stream and unchanged refs even with the flag (not a Clap error). First valid release no report, informational tombstone includes report with zero errors. Run the named Check.
4. In PROP-089 replace only `status="spec/done"` with `status="impl/done"` on the opening tags `COMPAT-PUBLISH-GATE`, `INSPECTORS-ARE-READ-ONLY` and `INSPECTORS-ARE-NOT-VERDICTS`. Verify the dependency tests for unchanged source/map bytes, no network/recipes and closed report member sets before promoting the shared rules.

**Not in this entry.** Changing the read-only inspector into an online command or bypassing lookup failures.

Entries that write `crates/vibe-cli/src/commands/registry/publish.rs`, `crates/vibe-cli/src/commands/registry/publish/layout.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `crates/vibe-cli/tests/cli_registry_publish_dry_run.rs`, `crates/vibe-cli/tests/cli_workspace_publish.rs`, `crates/vibe-cli/src/cli/registry/publish.rs` run one after another.
