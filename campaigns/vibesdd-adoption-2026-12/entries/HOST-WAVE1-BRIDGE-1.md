# HOST-WAVE1-BRIDGE-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`.

**Outcome.** An unselected consumer with no open change reaches architectural enrollment before the ordinary change-creation frontier.

**Write.** `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/frontier/recipe.rs`, `crates/vibe-workflow/src/tracks/mod.rs`, `crates/vibe-workflow/src/tracks/bridge.rs`, `crates/vibe-cli/tests/bridge_frontier.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test bridge_frontier legacy_enrollment_precedes_change_creation -- --exact && bash tools/cargo-test-ran.sh -p vibe-workflow --lib frontier::tests::frontier_uses_observations_and_halts -- --exact`

**Depends on.** WF-FRONTIER-ENGINE, WF-DIAGNOSE-CLI, AI-NATIVE-ACCEL-1

**Read first.** `WF-FRONTIER-ENGINE-5` inspection/creation ACK, M1 `frontier/recipe.rs`, `gates.rs::EffectManifest`, `diagnose.rs`, `WF-DIAGNOSE-CLI-3` CLI and M1 generic no-change regression.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED>. Status unchanged.

**Decisions already made.** No host-specific path in the engine. ≤200 implementation, ≤240 CLI tests, ≤60 wiring/docs. Rust ≤600 lines, scope/implements/verifies edges, doctests, fmt, Clippy `-D warnings`. Retain M1's generic inspection/creation path unchanged; select the new pre-enrollment prefix from observed legacy consumer state, not the mere fact that `change_id` is null.

**Tests and steps.**
1. Build `inventory(root)` from the selected consumer's manifest, resolved lock, selected process, existing native units and Git base (not published packages). Missing required inputs => `WF-PREREQUISITE-MISSING`; never init. For a legacy L5 inventory lacking the pair/selection, extend the initial read-only inspection prompt with a distinct enrollment-inventory ACK. Keep the existing M1 `{"change_id":null}` / selected-ID ACK schema and its generic response untouched, including in the M1 regression fixture. Only the distinct, verified inventory ACK requests the enrollment prefix; generic change creation cannot issue the enrolled-host completion witness without the checked selection and lock. Evidence schema: `{base_revision, manifest_sha256, lock_sha256, process, units_sha256}`; verify digests/selection by rereading this root; no change ID, `process_status` or baseline writes. Existing selected/generic M1 path without this legacy inventory predicate continues straight to M1 inspection. Do not silently change the M1 null-ACK or its expected response.
2. Inventory ACK yields the bounded enrollment proposal: exact manifest/lock edits and expected generated output paths/digests, process and pinned releases. Architectural gate binds immutable effect, candidate digest, base and step; strict/default pause `awaiting-owner`, invalid ACK refuses `WF-APPROVAL-REQUIRED` without mutation; yolo records `AutoYolo`. Show the approved install task, do not perform it in the engine. Post-install ACK carries actual manifest/lock hashes and installed identities; verify actual effect against approval at its authorized base and reject drift. Only then enter the ordinary inspection frontier. Null `change_id` there still issues bounded deterministic creation; only its next ACK names the actual created ID. An existing change can instead be selected by its real ID. No process-status call until selection.
3. Real CLI test: from an unselected committed consumer, empty change set, step through inventory ACK, architectural pause/decision (real test-owner proof or permitted automatic provenance), install in that temp root, ACK verified installation, inspect/ACK null, create exactly the issued change and ACK real ID. Assert no change before creation; independent already-selected root skips enrollment; malformed inventory, stale approval or wrong ID does not advance. Run the untouched M1 exact test as a second gate.

Entries that write crates/vibe-workflow/src/lib.rs run one after another. Entries that write crates/vibe-workflow/src/frontier/recipe.rs run one after another.
