# WF-FRONTIER-ENGINE-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Every owner gate binds the actual effect to an immutable digest and records only the provenance its control level permits.

**Write.** `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/gates.rs`, `crates/vibe-workflow/src/decision.rs`, `crates/vibe-workflow/tests/effect_digest_and_gate_matrix.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test effect_digest_and_gate_matrix effect_digest_and_gate_matrix -- --exact`

**Depends on.** WF-CORE-MODEL-2, WF-PORTABLE-STORE-2

**Read first.** `crates/vibe-workflow/src/control.rs` (level), `crates/vibe-workflow/src/model.rs` (GateClass, ApprovalProvenance), `crates/vibe-workflow/src/state.rs` (canonical encoder and generation), `crates/vibe-safefs/src/file/bounded.rs` (stable snapshot reads), `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml` (WF-DIGEST-APPROVAL).

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL>.

**Decisions already made.**
- Target ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]` with the exact Spec URI, doctests on public items in `src/lib.rs`, no `.unwrap()` or `.expect()` in domain code, `cargo fmt`, clippy `-D warnings`, zero new conform findings. Lead regenerates `specmap.json`. All workflow Rust paths in Write were absent (0 lines) at the planned commit.
- Export `pub mod gates; pub mod decision;`. `EffectManifest {schema:u32, action:EffectAction, selection:Option<String>, gate_reason:String, project:String, destination:String, session_id:String, step_id:String, base_revision:String, candidate_sha256:Vec<String>, fold:Vec<FileEffect>, cleanup:Vec<FileEffect>, tests:Vec<ArtifactDigest>, witnesses:Vec<ArtifactDigest>, skeptic:Vec<ArtifactDigest>}`. `FileEffect {path:String,before:Option<String>,after:Option<String>}`, `ArtifactDigest {path:String,sha256:String}`. Use explicit JSON null for absence; digest raw source bytes including dirty edits. Project identity comes from the selected consumer, not a path supplied in a receipt. Destination uses a portable identity; locally granted custom destinations require an independently bound opaque ID. Sort set arrays by bytes/digest and file arrays by portable path; reject aliases/duplicates. Hash canonical bytes from the store encoder; exclude the manifest digest and receipt from the preimage. Content-address files as `effects/<digest>/effect_manifest.json` and `effects/<digest>/receipt.json` inside the generation.
- `Receipt {schema:u32,effect_manifest_sha256:String,approval_mode:ControlLevel,gate_class:GateClass,provenance:ApprovalProvenance,actor:String,proof:Option<DetachedProof>}` with `DetachedProof {signer_id, signature_hex}`; proof absent for locally issued auto (a separate import attestation may subsequently authenticate its unchanged provenance); actor `system` for automatic, `human` only following independent proof. `GatePlan = AwaitingOwner | Automatic(ApprovalProvenance)`. Internal `gate_plan(level, &ObservedEffect)` accepts no caller-supplied class. Construct `ObservedEffect` only in the trusted recipe snapshot builder. Closed action kinds: diagnose, noncontract-update, promote, retire, merge, demote, boundary-selection, destructive-delete, resolve-divergence, product-freeze, enroll, publish. Reject unknown action encodings. Derive action from validated native operation, changed promise/section, deletion or placement (not requested prose); take after bytes from the held staged patch applied to reread before bytes, selection from affirmative bound evidence, tests/witness/review digests from verified artifacts and HEAD from actual target. A nominal noncontract-update altering a promise is architectural. Bind the typed action, selection and derived reason in canonical bytes. Classify from effect semantics, never lower on caller labels: promotion/new promise, retire/merge/demote, domain boundary, destructive deletion, divergence, product freeze, zero-bypass, publication = architectural. Pure diagnosis, reversible non-contract updates = routine. Ambiguous contract impact on a recognized operation is architectural. Every mode enforces missing selection on promotion and review/evidence/path/freshness checks before effects. No selection alone leaves `no norm yet`; explicit attempted promotion fails `WF-MISSING-SELECTION`.

**Tests and steps.**
1. Implement `EffectManifest::canonical_bytes(&self)->Result<Vec<u8>,WorkflowErrorCode>` and `digest(&self)->Result<String,WorkflowErrorCode>`. Verify actual selected files/tests/witnesses rather than caller-reported hashes; distinguish absent from empty. Rebuild before recording approval and before applying or issuing destructive instructions.
2. Implement all six matrix cells: strict pauses on either class, guarded auto-routine only for routine, yolo auto-yolo for both. Do not generate any human receipt here. Return a read-only decision sheet string headed `# DECISION-SHEET.md` with project, destination, revision, step, candidate set, fold/cleanup paths and exact digest; do not put a writable sheet inside the hash.
3. In `effect_digest_and_gate_matrix`, use these source bytes in `src/a.rs` before/after, and `tests/check.rs` as a selected test. Reorder inputs, expect identical bytes; change each bound field separately, expect different digest even with fixed HEAD. Inserting a receipt alongside the manifest cannot alter its digest. Cover every matrix cell, an actual staged removal of a named promise falsely labeled routine (the snapshot still classifies retirement and pauses in guarded mode), and attempted promotion without selection at all levels.
```text
before
```
```text
after
```
```text
check
```

**Not in this entry.** Trusting CLI actor claims, assigning identity based on a TTY, or treating yolo as authority to publish remotely.

Entries that write crates/vibe-workflow/src/lib.rs run one after another. Entries that write crates/vibe-workflow/src/gates.rs run one after another. Entries that write crates/vibe-workflow/src/decision.rs run one after another.
