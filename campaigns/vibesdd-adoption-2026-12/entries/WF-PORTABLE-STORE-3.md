# WF-PORTABLE-STORE-3

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A shared start or mutation publishes only the exact snapshot authorized by its pending decision.

**Write.** `crates/vibe-workflow/src/portable.rs`, `crates/vibe-workflow/src/state.rs`, `crates/vibe-workflow/src/publication.rs`, `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/publication/tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib publication::tests::shared_start_consumes_exact_preview -- --exact`

**Depends on.** WF-FRONTIER-ENGINE-2, WF-PORTABLE-STORE-2

**Read first.** `crates/vibe-workflow/src/state.rs` (Store, transact), `crates/vibe-workflow/src/portable.rs` (preflight), `crates/vibe-workflow/src/decision.rs` (clearance), `crates/vibe-safefs/src/transaction/tree/pinned.rs` (create_owned_child_exclusive), `crates/vibe-safefs/src/transaction/tree/ownership.rs` (publish_noreplace_to, reobserve_published), `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml` (WF-PORTABLE-STATE).

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE>.

**Decisions already made.**
- Target ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]` with the exact Spec URI, doctests on public items in `src/lib.rs`, no `.unwrap()` or `.expect()` in domain code, `cargo fmt`, clippy `-D warnings`, zero new conform findings. Lead regenerates `specmap.json`. All workflow Rust paths in Write were absent (0 lines) at the planned commit.
- Publication input is the sorted list of **all** outgoing application files (including previous effects, receipts and evidence retained in this generation) and their exact hashes plus scheme/version, destination identity, project, operation, request digest, source generation and proposed generation. Exclude only the current publication control envelope: its manifest, detached receipt and commit. State stores stable frontier data; compute the pending sheet/display from the view, never insert a local absolute path or a digest of itself in the payload. Envelope uses a closed schema with no arbitrary strings/extra assets: derive the manifest from the checked payload, validate the signed receipt, derive and compare exact canonical commit bytes (including its response) from request, generation and approved result. Recompute inventory and reject missing, extra or altered bytes, even inside last_response. Apply the same path/secret preflight to the entire final envelope. Display absolute local destination only outside portable results.
- For every publishable mutation, including a direct shared start, keep an exclusive **ignored**, local `pending.json` and immutable staged candidate keyed by session ID, original request digest, source/issued generation and manifest digest. Journal old/new identity per STORE-2. No shared leaf, changed published generation or second writable locator before authorization. Strict/guarded: initial call returns stable ID, pending token and sheet; repeated identical request/status/non-ACK next find the same pending proposal without a retry. Status overlays this pending result on the committed frontier; no read creates a locator.

**Tests and steps.**
1. `decide` names pending token, step and digest; rebuild and compare original bound inputs, consume signed clearance to install **that original operation** and its detached receipt as one generation, not a second decision publication. Keep the most recent consumed pending token, original request digest and decision digest in its local completion intent, bound to the committed result/generation. Until the next distinct commit replay either delivery; thereafter enforce the normal stale token rule. Never execute twice. Stale input rejects consumption with zero committed mutation; an explicit refreshed original operation may replace the pending candidate with a new token/digest under lock. A lost response before/after cutover recovers by identity and original digest. A later write requires its own preview and clearance. Local decision recordings and non-frontier moves do not replace the status prompt with the operation result.
2. `shared_start_consumes_exact_preview`: in temp Git with ignored local roots and actual fixed base, call strict shared start, inspect/status/next, attempt invalid decision, supply separately signed proof to the real kernel, interrupt/retry and observe exactly generation 1 and the same creation ID. Next changed bytes pause again, stale approval refuses; authorize the second snapshot exactly once. Repeat on granted tracked custom; include initial and late secret, mutation of envelope response, ignored descendant, stale destination and local display path controls. Decode every published file, reconstruct approved bytes from final payload and validate all three excluded envelope files. Verify status after decision and no stage/git-index mutation on refusal.

**Not in this entry.** Relocation cutover, crash cleanup of moves, imported authority or the portable-state status change.

Entries that write crates/vibe-workflow/src/portable.rs run one after another. Entries that write crates/vibe-workflow/src/state.rs run one after another. Entries that write crates/vibe-workflow/src/lib.rs run one after another.
