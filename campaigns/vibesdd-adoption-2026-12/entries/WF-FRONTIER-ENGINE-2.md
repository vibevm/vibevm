# WF-FRONTIER-ENGINE-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Only a fresh effect with independently verified owner authorization can consume a paused human gate.

**Write.** `crates/vibe-workflow/src/decision.rs`, `crates/vibe-workflow/src/gates.rs`, `crates/vibe-workflow/src/state.rs`, `crates/vibe-workflow/src/decision/tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib decision::tests::human_confirmation_is_out_of_band -- --exact`

**Depends on.** WF-FRONTIER-ENGINE-1, WF-DIAGNOSE-CLI-2

**Read first.** `crates/vibe-workflow/src/decision.rs` (EffectManifest and Receipt), `crates/vibe-workflow/src/gates.rs` (GatePlan), `crates/vibe-workflow/src/state.rs` (transact), `crates/vibe-workflow/src/portable.rs` (preflight), `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml` (WF-DIGEST-APPROVAL).

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL>.

**Decisions already made.**
- Target ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]` with the exact Spec URI, doctests on public items in `src/lib.rs`, no `.unwrap()` or `.expect()` in domain code, `cargo fmt`, clippy `-D warnings`, zero new conform findings. Lead regenerates `specmap.json`. All workflow Rust paths in Write were absent (0 lines) at the planned commit.
- `confirm` accepts actual snapshot, submitted digest, actor and detached proof bytes. Only the production Ed25519 `TrustStore` (CLI-2) verifies the framed decision; never take a verifier or a trusted key from transport arguments. Echo, TTY, review note and agent/relay labels convey no authority. A relay with independently valid proof is not rejected merely for relaying it.
- `validate_import` rebuilds from actual project, destination, logical step, candidates, dirty material and current HEAD. Require the exact manifest hash, compatible mode/class/provenance and independent signature against locally pinned keys, including on imported `auto-routine` and `auto-yolo`. A separate signed import attestation authenticates an automatic receipt without changing its original provenance. Without it, or on any mismatch, return `awaiting-owner`, even under yolo. Do not retry under a less restrictive level or adopt portable TOML as authority.

**Tests and steps.**
1. Implement the checked constructor in state.rs: issue a nonserializable `VerifiedPublication` only after recomputation and the effective matrix/provenance check. Bind parent+suffix identity, selected immutable payload, actual base and request; revalidate before install. Local automatic issuance works only on the current invocation of that matrix, not by accepting an imported object. Return `WF-STALE-APPROVAL` for changed local material, `WF-APPROVAL-REQUIRED` for attempted consumption without authority. No writes on refusal.
2. In `human_confirmation_is_out_of_band` drive Store::transact on an actual shared generation with a newly computed snapshot and independently signed fixture proof. Verify missing proof, changed dirty test with same HEAD, wrong destination, wrong step and stale HEAD refuse without changing generation or index. Exact proof commits once, with detached human-confirmed receipt; the manifest bytes do not change. Repeat import validation for each provenance with correct attestation, missing attestation and tampered bytes. STORE-5 repeats on a fresh checkout. Use the same crate-internal offline trust fixture as CLI-2 in the named crate unit-test module; no public constructor.

**Not in this entry.** Opening a shared start, key enrollment, changing control level, remote publication or closing the digest fact before end-to-end CLI consumption.

Entries that write crates/vibe-workflow/src/decision.rs run one after another. Entries that write crates/vibe-workflow/src/gates.rs run one after another. Entries that write crates/vibe-workflow/src/state.rs run one after another.
