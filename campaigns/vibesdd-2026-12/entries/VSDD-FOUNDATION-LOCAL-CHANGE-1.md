# VSDD-FOUNDATION-LOCAL-CHANGE-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The real schema-1 reader accepts both zero-origin spellings with equal identities and preserves frozen bound-change identities.

**Write.** `crates/vibe-core/src/manifest/change/mod.rs`, `crates/vibe-core/src/manifest/change/validation.rs`, `crates/vibe-core/src/manifest/change/m_02_b_1_cases.rs`, `formats/corpora/change-manifest/e1/valid/local-omitted.toml`, `formats/corpora/change-manifest/e1/valid/local-empty.toml`, `formats/corpora/change-manifest/e1/semantic-gap/duplicate-origin.toml`, `formats/corpora/change-manifest/e1/semantic-gap/malformed-capture.toml`, `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib foundation_local_corpus`

**Depends on.** none

**Read first.**
- `crates/vibe-core/src/manifest/change/mod.rs`: Wire and ChangeManifest::parse_str.
- `crates/vibe-core/src/manifest/change/validation.rs`: validate.
- `crates/vibe-core/src/manifest/change/identity.rs`: Framed and intent_identity.
- `crates/vibe-core/src/manifest/change/delta.rs`: ChangeDelta::identity.
- `crates/vibe-core/src/manifest/change/m_02_b_1_cases.rs`: context, TEXT, registered_authored_corpus_matches_shared_validator.
- `formats/corpora/change-manifest/e1/valid/representative.toml`: canonical fixture bytes.
- `crates/vibe-core/src/manifest/change/work.rs`: WorkGraph::parse_documents.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-LOCAL-ORIGINS`, `spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-INDEPENDENT-IDENTITIES`, `spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR`. Status: CHANGE-AUTHORED-GRAMMAR and CHANGE-INDEPENDENT-IDENTITIES become impl/done in this entry; CHANGE-LOCAL-ORIGINS awaits the scaffold and command floor.

**Decisions already made.**
- Keep Wire.origins required for pilot0. In parse_epoch only when epoch == 1, supply an empty origins array for an absent root key at deserialization (never rescue a malformed supplied value or alter authored bytes used for identity/migration). Remove nonempty check for epoch 1 only, retain full per-origin/citation, role, path and duplicate validation. Keep schema, registered format and digest code unchanged. Golden hashes below are lowercase hex with sha256: wire prefix. No stale binary/two checkouts required.
- Baseline file lines (0 = new): crates/vibe-core/src/manifest/change/mod.rs (422), crates/vibe-core/src/manifest/change/validation.rs (240), crates/vibe-core/src/manifest/change/m_02_b_1_cases.rs (327), formats/corpora/change-manifest/e1/valid/local-omitted.toml (0), formats/corpora/change-manifest/e1/valid/local-empty.toml (0), formats/corpora/change-manifest/e1/semantic-gap/duplicate-origin.toml (0), formats/corpora/change-manifest/e1/semantic-gap/malformed-capture.toml (0). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Build local-omitted.toml by removing bytes from [[origins]] up to but not including first [[documents]] from representative. For local-empty.toml insert origins = [] on its own line immediately before [change]. Derive duplicate-origin fixture by repeating that whole origin segment immediately before [[documents]], malformed-capture by replacing just manifest_sha256 with "broken". Do not edit representative.
2. In m_02_b_1_cases add foundation_local_corpus using context(), ID and ChangeManifest::parse_str, rooted at registered corpus. Parse all fixtures, check equality of local origins and intent/work/delta digests, the fixed oracle values for bound and both locals, Origin for duplicate/malformed. NormativeInput bytes intent.md=Intent, acceptance.md=Accept; empty work WorkGraph::parse_documents(&[]); empty ChangeDelta::parse_str("schema = 1", &change), identity with no payload bytes. Check frozen 1.0.13 negatives separately with a test-only old-wire adapter: require origins key via TOML deserialize; parse with real reader, reject empty as ChangeErrorKind::Origin. Assert omitted Syntax, explicit empty Origin, representative valid. In the same foundation_local_corpus gate call the real plan_change_migration with source_epoch 0, target 1 and CHANGE_UPGRADE, generated chg- ID matching its directory and otherwise valid pilot input: omitted origins -> Syntax, explicit [] -> Origin, and bound pilot input still proposes migration. Record old error kinds as constants, not as errors expected of current reader.
3. Keep existing corpus runner active and add each new path to its existing accepted/refused expectations. Literal digest oracle in order: bound intent, local intent, empty work, empty delta.
```text
sha256:d458a2344ae4bf1014327d2a9fe8afb0c60331e9cd243a01ed089d72a310157b
sha256:59726c85c24f8520c6882e1183fd6bd79e9036a8fedad70641ab04f2f145bc4b
sha256:9d54a57e6e75fd576cfae29fa29e1fe227cc69be129fac6c93645cc954939959
sha256:1f70836e575183563ba96de4ec9925f14eb4be59d98287e07814f2d2ec6f6b70
```
4. In the listed PROP change only the start-tag status from spec/done to impl/done on CHANGE-AUTHORED-GRAMMAR and CHANGE-INDEPENDENT-IDENTITIES.

**Not in this entry.** Changing existing digest recipes, version bumping or altering package publication.

Entries that write `crates/vibe-core/src/manifest/change/mod.rs`, `crates/vibe-core/src/manifest/change/validation.rs`, `crates/vibe-core/src/manifest/change/m_02_b_1_cases.rs`, `formats/corpora/change-manifest/e1/valid/local-omitted.toml`, `formats/corpora/change-manifest/e1/valid/local-empty.toml`, `formats/corpora/change-manifest/e1/semantic-gap/duplicate-origin.toml`, `formats/corpora/change-manifest/e1/semantic-gap/malformed-capture.toml`, `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml` run one after another.
