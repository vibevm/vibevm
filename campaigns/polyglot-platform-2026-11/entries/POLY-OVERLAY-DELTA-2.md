# POLY-OVERLAY-DELTA-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `ChangeDelta::identity` returns the `sha256:vibe-change-delta-v1` digest of a delta and its payload bytes, equal to a fixed test vector, unchanged by comments and blank lines and changed by one payload byte or one pin.

**Write.** `crates/vibe-core/src/manifest/change/delta.rs`, `crates/vibe-core/src/manifest/change/identity.rs`, `crates/vibe-core/src/manifest/change/delta_cases.rs`, `crates/vibe-core/src/manifest/change/mod.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::change::delta_cases::delta_identity`

**Depends on.** POLY-OVERLAY-DELTA-1

**Read first.**
- `crates/vibe-core/src/manifest/change/identity.rs` (struct `Framed` and its methods `new`, `field`, `count`, `finish`; `IntentIdentity` with `recipe()`/`digest()` as the shape to copy; `NormativeInput` as the shape of a caller-supplied byte observation)
- `crates/vibe-core/src/manifest/change/delta.rs` (from POLY-OVERLAY-DELTA-1: `ChangeDelta`, `Operation`, `BasePin::as_wire`, `DeltaError`, `DeltaErrorKind`)
- `crates/vibe-core/src/manifest/change/delta_cases.rs` (from POLY-OVERLAY-DELTA-1: `change()`, `DELTA`)
- `crates/vibe-core/src/manifest/change/mod.rs` (`ChangeManifest::id`, `coordinate`, `selected_node`; the `pub use delta::...` line)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (fact DELTA-IDENTITY)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-IDENTITY. Status: DELTA-IDENTITY becomes impl/done in this entry.

**Decisions already made.**
- Reuse, do not copy, the framing of `identity.rs`: change `struct Framed(Sha256);` to `pub(super) struct Framed(Sha256);` and the four methods `fn new`, `fn field`, `fn count`, `fn finish` to `pub(super) fn`. `fn scope` stays private. Nothing else in `identity.rs` changes; the intent and work digests stay byte-identical (the existing test `framing_is_unambiguous_and_versioned` in `m_02_b_2_cases.rs` keeps its fixed vector).
- New items in `delta.rs`, each public type with a compiled doctest:
  - `pub const DELTA_RECIPE: &str = "sha256:vibe-change-delta-v1";`
  - `#[derive(Debug, Clone, Copy)] pub struct DeltaPayload<'a> { pub path: &'a str, pub bytes: &'a [u8] }` — the exact bytes of one payload file the caller read, keyed by the `payload` value of its operation.
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct DeltaIdentity { recipe: &'static str, digest: String }` with `pub fn recipe(&self) -> &'static str` and `pub fn digest(&self) -> &str`.
  - In `impl ChangeDelta`: `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-IDENTITY")] pub fn identity(&self, change: &ChangeManifest, payloads: &[DeltaPayload<'_>]) -> Result<DeltaIdentity, DeltaError>`.
- The digest input, in this order: `Framed::new(DELTA_RECIPE)` (recipe bytes, then `\0epoch=1\0`); `field("schema", 1u32.to_be_bytes())`; `field("change", change.id().as_str())`; `field("coordinate", change.coordinate())`; `field("node", change.selected_node())`; `count("operations", n)`; then for each operation in ascending byte order of `id` exactly nine fields: `id`, `class` (`as_str()`), `target`, `parent`, `base` (`as_wire()`), `to_key`, `reason`, `heir`, `payload` — a field the operation does not have is framed with an empty value, and the value of `payload` is the bytes of the `DeltaPayload` whose `path` equals the operation's `payload`. `finish()` gives `sha256:` plus lowercase hex.
- The payload observations must be exactly the set of `payload` values of the operations. Two observations with one `path`: `DeltaError { kind: Payload, operation: "document", key: "payload", reason: "duplicate payload observation" }`. A missing or an extra observation: same kind, operation and key, reason `exact payload observation set required`. Both are checked before hashing.
- Fixed vectors (computed independently from the framing rule, coordinate `org.fixture/alpha`, node `.`, change `chg-0123456789abcdef0123456789abcdef`): `DELTA` with payload bytes `ONE` for `payload/op-1.xml` and `THREE` for `payload/op-3.xml` gives `sha256:dfed2ced8a4811da8a476b880c4b62bb5c3eb88aefb1066847752d5262a77e99`; the same with `ONF` instead of `ONE` gives `sha256:b72641749b0a38640a8fb87d19e34428bd6ed3d2ed3b2b45561120faeeb7c3d4`; an empty delta gives `sha256:1f70836e575183563ba96de4ec9925f14eb4be59d98287e07814f2d2ec6f6b70`. If the code gives another value, the code is wrong, not the vector: do not edit the vectors.
- No `unwrap`/`expect` in production code. `delta.rs` stays under 600 lines (`wc -l` before finishing); `identity.rs` is 238 lines and does not grow. clippy `-D warnings` applies.

**Tests and steps.**
1. In `identity.rs` make `Framed` and its four methods `pub(super)` as stated.
2. In `delta.rs` add `DELTA_RECIPE`, `DeltaPayload`, `DeltaIdentity` and `ChangeDelta::identity` (use `super::identity::Framed`). Doctests: `DeltaPayload` — `let p = DeltaPayload { path: "payload/op-1.xml", bytes: b"ONE" }; assert_eq!(p.bytes.len(), 3);`; `DeltaIdentity` — the hidden `ChangeManifest` setup of the `ChangeDelta` doctest, then `let id = ChangeDelta::default().identity(&change, &[]).unwrap(); assert_eq!(id.recipe(), DELTA_RECIPE); assert!(id.digest().starts_with("sha256:"));`.
3. In `mod.rs` extend the `pub use delta::{...}` line with `DELTA_RECIPE, DeltaIdentity, DeltaPayload`.
4. In `delta_cases.rs` add test `delta_identity_frames_operations_and_payload_bytes` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-IDENTITY")]`:
```
let c = change();
let delta = ChangeDelta::parse_str(DELTA, &c).unwrap();
let payloads = [
    DeltaPayload { path: "payload/op-1.xml", bytes: b"ONE" },
    DeltaPayload { path: "payload/op-3.xml", bytes: b"THREE" },
];
let id = delta.identity(&c, &payloads).unwrap();
assert_eq!(id.recipe(), DELTA_RECIPE);
assert_eq!(id.digest(), "sha256:dfed2ced8a4811da8a476b880c4b62bb5c3eb88aefb1066847752d5262a77e99");
let decorated = DELTA.replace("schema = 1\n", "schema = 1 # epoch\n\n# another comment\n");
assert_eq!(ChangeDelta::parse_str(&decorated, &c).unwrap().identity(&c, &payloads).unwrap(), id);
let one_byte = [DeltaPayload { path: "payload/op-1.xml", bytes: b"ONF" }, payloads[1]];
assert_eq!(delta.identity(&c, &one_byte).unwrap().digest(), "sha256:b72641749b0a38640a8fb87d19e34428bd6ed3d2ed3b2b45561120faeeb7c3d4");
let repinned = DELTA.replace(&"a".repeat(64), &"c".repeat(64));
assert_ne!(ChangeDelta::parse_str(&repinned, &c).unwrap().identity(&c, &payloads).unwrap(), id);
assert_eq!(ChangeDelta::default().identity(&c, &[]).unwrap().digest(), "sha256:1f70836e575183563ba96de4ec9925f14eb4be59d98287e07814f2d2ec6f6b70");
```
5. Test `delta_identity_needs_the_exact_payload_set` (same `verifies` edge): `delta.identity(&c, &payloads[..1])` and `delta.identity(&c, &[payloads[0], payloads[1], DeltaPayload { path: "payload/extra.xml", bytes: b"" }])` both give `kind == DeltaErrorKind::Payload` and `reason == "exact payload observation set required"`; `delta.identity(&c, &[payloads[0], payloads[0], payloads[1]])` gives reason `duplicate payload observation`.
6. In `PROP-080-overlay-operations-and-fold.xml` replace `<DELTA-IDENTITY fact="true" status="spec/done">` with `<DELTA-IDENTITY fact="true" status="impl/done">`. Run the check, then `cargo test -p vibe-core --lib manifest::change::m_02_b_2_cases` (the existing identity vectors must still pass), `cargo fmt -p vibe-core` and `cargo clippy -p vibe-core --all-targets -- -D warnings`.

**Not in this entry.** Reading payload files from disk (POLY-OVERLAY-MODEL-1), any change to the intent or work recipes, and the closure file.

Entries that write `crates/vibe-core/src/manifest/change/mod.rs`, `delta.rs`, `delta_cases.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
