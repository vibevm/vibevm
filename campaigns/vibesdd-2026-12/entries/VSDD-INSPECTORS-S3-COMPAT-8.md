# VSDD-INSPECTORS-S3-COMPAT-8

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Spot package publication checks the verified catalog’s previous release before sending a package.

**Write.** `crates/vibe-cli/src/commands/registry/publish/spot.rs`, `crates/vibe-cli/src/commands/registry/publish/spot_compat.rs`, `crates/vibe-cli/tests/spot_anchor_gate.rs`, `crates/vibe-cli/src/cli/registry/publish.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test spot_anchor_gate spot_anchor_lookup_is_not_absence`

**Depends on.** `VSDD-INSPECTORS-S3-COMPAT-6`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-cli/src/commands/registry/publish/spot.rs`: run, dry_run branch, SpotCatalogClient::open and publish_with_repo_label.
- `crates/vibe-registry/src/spot/catalog/backend.rs`: list_versions, fetch_package_default and materialize_verified_package.
- `crates/vibe-cli/src/cli/registry/publish.rs`: RegistryPublishArgs.
- `crates/vibe-publish/src/compat/gate.rs`: gate.
- `crates/vibe-cli/tests/cli_spot_batch_publish.rs`: hermetic transport setup.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE`. Leave statuses unchanged.

**Decisions already made.**
- Add `#[arg(long)] pub allow_breaking_anchors:bool` to shared RegistryPublishArgs. This is the one flag declaration for all target transports. No flag changes enrollment, trust, snapshot verification, offline policy or auth. Do not change unrelated tg spot commands.
- Baseline wc -l in Write order: 155, new, new, 74. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. In spot_compat add `check(client:&SpotCatalogClient,staged_payload:&Path,allow:bool)->anyhow::Result<Option<CompatReport>>`: inventory only the private candidate snapshot, list_versions on exact group/name, greatest lower; fetch_package_default and materialize_verified_package into TempDir only when selected, verify coordinate/version and call shared gate. Error mapping distinguishes unreadable verified snapshot from valid empty version list.
2. Stage the candidate once (same file inclusion and containment rules as the sender) in an owned private temp directory. Derive package identity, anchor inventory and PublishPackageRequest.package_dir from that same directory; retain it through the final send and never reopen mutable source for payload bytes. Call check before first Spot mutator and before returning successful dry-run (observe using allowed catalog access, never send on dry-run). Add anchor_compat object to JSON/summary text only when comparison happened; breaking refusal renders completed report, lookup refusal never invents one. Retain all transport options/credential handling.
3. In `spot_anchor_lookup_is_not_absence` use this fixture:
~~~~text
org.acme/auth@1.0.0
org.acme/auth@1.1.0
~~~~
Use fixture transport/catalog with prior containing plain Old, removed in candidate. Verify refusal and no new messages; alternate failed catalog read with bypass still no sends and replay-target-not-found. At a deterministic boundary between inspection and send, change the original source; recover the sent package from the fixture transport and assert its D.xml and anchor inventory equal the inspected snapshot, not the new source. Verified empty catalog dry-run returns no comparison. Use real binary via UserScratch and FileMockTelegramTransport as in cli_spot_batch_publish.rs, never the network. The dry-run target lookup honors offline mode: an inaccessible expected baseline refuses even during preview. Run the named Check.

**Not in this entry.** Publishing to a live account or treating missing credentials as first release.

Entries that write `crates/vibe-cli/src/commands/registry/publish/spot.rs`, `crates/vibe-cli/src/cli/registry/publish.rs` run one after another.
