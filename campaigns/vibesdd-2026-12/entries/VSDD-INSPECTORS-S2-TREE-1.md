# VSDD-INSPECTORS-S2-TREE-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Decompiled boot contributions carry the raw-byte digest and the byte range it covers without changing v1 serialization.

**Write.** `crates/vibe-workspace/src/tree/model.rs`, `crates/vibe-workspace/src/tree/artifacts.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib static_digest_raw_bytes`

**Depends on.** none

**Read first.**
- `crates/vibe-workspace/src/tree/model.rs`: StaticContribution.
- `crates/vibe-workspace/src/tree/artifacts.rs`: decompile_static, line_starts and offset.
- `crates/vibe-cli/tests/tree_fixture.rs`: tree_json_counts_crlf_contribution_bytes_exactly.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#TREE-SEGMENT-HASHES`. Leave statuses unchanged.

**Decisions already made.**
- Add #[serde(skip)] fields `content_sha256:String`, `hash12:String`, `body_start:usize`, `body_end:usize` (exclusive) to StaticContribution. Only decompile_static constructs it. Empty body hashes SHA256 of zero bytes; no sha256: prefix.
- Baseline wc -l in Write order: 380, 488. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Compute both offsets with the existing body_start/body_end line indices; use SHA-256 over text.as_bytes()[start..end], lowercase hex via format!("{:x}", sha2::Sha256::digest(bytes)). First 12 ASCII characters give hash12. Reuse the same offsets for bytes. Preserve marker handling for legacy and generated multiline provenance.
2. In `static_digest_raw_bytes` use this fixture:
~~~~text
<!-- vibe:static host — rules.md -->
A
<!-- vibe:static host — tail.md -->
~~~~
Run with CRLF including terminal CRLF; expect digest 26ffd5886253906a36a7ea0f6e26056fc36472626cb4894bcb100a34dc69d1db and the zero-byte digest on the empty last body; LF variant must differ. Assert no added key in serde_json::to_value for either row. Run the named Check.

**Not in this entry.** Publishing the v2 schema or changing v1.

Entries that write `crates/vibe-workspace/src/tree/model.rs`, `crates/vibe-workspace/src/tree/artifacts.rs` run one after another.
