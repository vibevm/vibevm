# HOST-WAVE1-BRIDGE-5

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`.

**Outcome.** A read-only release verifier rejects changed Wave 1 lock bytes or source payloads even when package versions still match.

**Write.** `crates/vibe-cli/tests/wave1_release_identity.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test wave1_release_identity wave1_lock_and_source_identity -- --exact`

**Depends on.** HOST-WAVE1-BRIDGE-2

**Read first.** BRIDGE-2 accepted `wave1-lock.json`, `crates/vibe-registry/src/shippable.rs::compute_content_hash_with`, `crates/vibe-registry/src/local_registry.rs` lock hash producer, `vibe.lock` and both sealed source slots.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED>. Status unchanged.

**Decisions already made.** ≤250 authored lines including fixture controls. Use the existing registry lock recipe, not git tree OIDs or the XML materialization digest. Test scope/verifies edge, fmt and Clippy `-D warnings`.

**Tests and steps.**
1. Lead provides the independently recorded immutable enrollment receipt commit in `WAVE1_ENROLLMENT_COMMIT` at each acceptance gate. Read receipt AND original `vibe.lock` using `git show <accepted-oid>:<path>`; verify ancestry, exact lock bytes/hash, the two selected coordinates/version/content_hash values and source trees at that enrollment commit. Do not trust a replacement receipt at HEAD or an OID derived from its contents. For ordinary test runs resolve the first commit adding the receipt on the accepted first-parent history; a supplied bad/missing gate anchor is always an error.
2. Against the current selected host require byte equality of the complete lock with the accepted bytes. For both canonical sealed source slots recompute shippable-tree digests (including dormant recipes) via the recipe identified by each lock hash; compare against original lock and receipt. No writes or regeneration, no source URL fetch. Run control mutations in disposable copies: change one dormant recipe while retaining the same version/lock/receipt; change only lock bytes, and replace current receipt as a false anchor. Each must fail independently; actual host and accepted receipt remain untouched.
3. **Mandatory Lead gates:** at Wave 1 pilot acceptance, Wave 2 DESLOP close and Wave 3 MIG close run the exact Check above with the original `WAVE1_ENROLLMENT_COMMIT` from Lead acceptance and record anchor OID, current subject OID and result. A corpus-only green is insufficient at either later wave. Do not edit M3/M4 packets or sealed package bytes in this atom.
