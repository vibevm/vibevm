# WF-DIAGNOSE-CLI-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate implementation anchors by item name.

**Outcome.** Pinned local Ed25519 keys verify an independently signed workflow decision offline.

**Write.** `crates/vibe-workflow/Cargo.toml`, `Cargo.lock`, `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/trust.rs`, `crates/vibe-workflow/src/trust/tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib trust::tests::pinned_signer_known_answer -- --exact`

**Depends on.** WF-FRONTIER-ENGINE-1

**Read first.** `Cargo.toml` (workspace ring), `Cargo.lock` (ring 0.17.14), `crates/vibe-workflow/src/decision.rs` (manifest/receipt), PROP-093 control and Stage H trust decision.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL>.

**Decisions already made.** Budget ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and exact `implements` edges on the implementing items, doctests on public exports, no `.unwrap()`/`.expect()` in domain code; `cargo fmt`, clippy `-D warnings`, `cargo xtask conform check` with zero new findings. Only the lead regenerates `specmap.json`.

**Tests and steps.**
1. Implement the fixed production Ed25519 verifier in `vibe-workflow::trust`, available to both adapters without a dependency on either. Add `ring.workspace = true` unless present, regenerate Cargo.lock only via Cargo. Use `ring::signature::UnparsedPublicKey` with `ED25519`. TrustStore loads only `~/.vibe/trust/workflow-signers.toml` relative to the independently resolved owner home (OS account home for production; fail closed if identity/home isolation cannot be established). No lookup in cwd, project, session, environment-specified trust file, network, OS command or fallback keyring. Held no-follow bounded reads, safe ancestors/owner permissions; keys must not be modifiable by the requesting agent. Same-user unrestricted shell is not separation: absent independent protection of the owner trust source, fail closed. Never generate or read a private key.
2. Strict schema `schema=1`, `[[signers]]` rows `id`, `public_key_hex` (32 raw bytes); reject duplicate IDs/keys, unsupported schema and malformed lengths. Proof carries only signer_id and 64-byte signature. Signed bytes are compact canonical UTF-8 JSON with protocol `vibe-workflow-decision-v1`, project, session_id, step_id, current base_revision, effect_manifest_sha256, approval_mode, gate_class and original provenance; use the manifest/actual fields, not echo fields. For import bind the same envelope and provenance, rejecting substitution between human and automatic decisions. No transport-supplied trust key or CLI flag. Caller can convey detached proof only.
3. Crate-internal constructor accepts a held owner root for unit tests only; production selection has no public path override. Check fixed seed/public bytes and precomputed independently signed known-answer message/signature offline (do not generate the expected result with the verifier under test). Then test missing signer/trust file, invalid schema, altered message/hash/HEAD, signature or provenance, unsafe path and unknown key, plus the real file reader on the fixed relative path under a held test home. CLI-3 tests real default-location wiring in an isolated OS-user home; private test fixtures never ship as trusted keys. Keep verifier independent of policy, state advancement and fact closure.

Entries that write crates/vibe-workflow/Cargo.toml run one after another. Entries that write Cargo.lock run one after another. Entries that write crates/vibe-workflow/src/lib.rs run one after another.
