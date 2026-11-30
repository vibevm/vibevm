# POLY-WRITEBACK-APPLY-4

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_core::manifest::change::dialect_delta_identity(change, coordinate, node, operations)` returns the `sha256:vibe-change-delta-v1` identity of a dialect change with the framing of PROP-080 DELTA-IDENTITY and the values of PROP-082 OPENSPEC-DELTA-IDENTITY (operations in ascending byte order of `id`, an empty value for every field an operation lacks, the raw block text as payload), equal to fixed test vectors, and to the native vector for an empty change.

**Write.** `crates/vibe-core/src/manifest/change/pins.rs`, `crates/vibe-core/src/manifest/change/dialect_identity_cases.rs` (new), `crates/vibe-core/src/manifest/change/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::change::dialect_identity_cases`

**Depends on.** POLY-WRITEBACK-PINS-1, POLY-OVERLAY-DELTA

**Read first.**
- `crates/vibe-core/src/manifest/change/identity.rs`: `struct Framed` and its methods `new`, `field`, `count`, `finish`, which POLY-OVERLAY-DELTA-2 made `pub(super)` (so a sibling module of `manifest::change` reaches them as `super::identity::Framed`).
- `crates/vibe-core/src/manifest/change/delta.rs` (POLY-OVERLAY-DELTA): `DELTA_RECIPE`, `ChangeDelta::identity` (the framing to copy, field by field), `Operation { id, class, target, parent, base, to_key, reason, heir, payload }`, `OperationClass::as_str`, `BasePin::as_wire`.
- `crates/vibe-core/src/manifest/change/pins.rs` (POLY-OPENSPEC-CHANGE, POLY-WRITEBACK-PINS-1): its `use` lines and its end.
- `crates/vibe-core/src/manifest/change/mod.rs`: the `pub use pins::{..};` line and the `#[cfg(test)]` module lines.
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`: DELTA-IDENTITY; `PROP-082-openspec-dialect.xml`: OPENSPEC-DELTA-IDENTITY, DELTA-REQUIREMENT-BLOCK.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-DELTA-IDENTITY` (the framing; the closure that records it is POLY-WRITEBACK-APPLY-5). No status changes in this entry.

**Decisions already made.**
- The check before and after the work: no test module `dialect_identity_cases` exists today, so the filter matches nothing and the wrapper exits 1. After the work one test runs and passes.
- The caller gives each operation with the exact bytes its identity frames as `payload` (for an OpenSpec `add` or `replace`, the raw text of its block with LF line endings and without trailing whitespace; empty for every other class). The operation's own `payload` field is not framed. `base` is `as_wire()` or empty; `parent`, `to_key`, `reason` and `heir` are empty where the operation has none.
- Add to `pins.rs` (with the `use` of `super::identity::Framed`, `super::DELTA_RECIPE` and `super::Operation`), exactly:
  ```rust
  /// One operation of a dialect change and the bytes its identity frames as
  /// `payload` (PROP-082 OPENSPEC-DELTA-IDENTITY).
  ///
  /// ```
  /// use vibe_core::manifest::change::*;
  /// let op = Operation {
  ///     id: "op-remove-1".into(),
  ///     class: OperationClass::Remove,
  ///     target: "spec://org.acme/auth/openspec/session#Legacy_grace".into(),
  ///     parent: None,
  ///     base: BasePin::Unpinned,
  ///     to_key: None,
  ///     reason: None,
  ///     heir: None,
  ///     payload: None,
  /// };
  /// let item = DialectPayload { operation: &op, payload: b"" };
  /// assert!(dialect_delta_identity("retire", "org.acme/auth", ".", &[item]).starts_with("sha256:"));
  /// ```
  #[derive(Debug, Clone, Copy)]
  pub struct DialectPayload<'a> {
      pub operation: &'a Operation,
      pub payload: &'a [u8],
  }

  /// The delta identity of a dialect change: the recipe `sha256:vibe-change-delta-v1`
  /// and the framing of PROP-080 DELTA-IDENTITY with the change name, the
  /// coordinate and the node of the selected project, and the operations in
  /// ascending byte order of `id`.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-DELTA-IDENTITY")]
  pub fn dialect_delta_identity(
      change: &str,
      coordinate: &str,
      node: &str,
      operations: &[DialectPayload<'_>],
  ) -> String {
      let mut framed = Framed::new(DELTA_RECIPE);
      framed.field("schema", 1u32.to_be_bytes());
      framed.field("change", change);
      framed.field("coordinate", coordinate);
      framed.field("node", node);
      framed.count("operations", operations.len());
      let mut sorted: Vec<&DialectPayload<'_>> = operations.iter().collect();
      sorted.sort_by(|a, b| a.operation.id.as_bytes().cmp(b.operation.id.as_bytes()));
      for item in sorted {
          let op = item.operation;
          framed.field("id", &op.id);
          framed.field("class", op.class.as_str());
          framed.field("target", &op.target);
          framed.field("parent", op.parent.as_deref().unwrap_or_default());
          framed.field("base", op.base.as_wire().unwrap_or_default());
          framed.field("to_key", op.to_key.as_deref().unwrap_or_default());
          framed.field("reason", op.reason.as_deref().unwrap_or_default());
          framed.field("heir", op.heir.as_deref().unwrap_or_default());
          framed.field("payload", item.payload);
      }
      framed.finish()
  }
  ```
- `mod.rs`: add `DialectPayload` and `dialect_delta_identity` to the `pub use pins::{..};` line, and `#[cfg(test)]` with `mod dialect_identity_cases;` after the `mod pins_render_cases;` line.
- Test vectors, computed independently from the framing rule (the same model gives the published empty-delta vector of POLY-OVERLAY-DELTA-2): see step 2. If the code gives another value, the code is wrong, not the vector: do not edit the vectors.
- Gates: `vibe-core` is gated and in `gated_pub_doctest`: the new public type carries the doctest above; no `unwrap` or `expect` in production code. File budget 600: `pins.rs` grows by about 60 lines (`wc -l`); `identity.rs` does not change. Run `cargo test -p vibe-core --doc DialectPayload`, `cargo test -p vibe-core --lib manifest::change::m_02_b_2_cases` and `cargo test -p vibe-core --lib manifest::change::delta_cases` (the native identities stay), `cargo fmt -p vibe-core`, `cargo clippy -p vibe-core --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add `DialectPayload` and `dialect_delta_identity` to `pins.rs` and the lines to `mod.rs`.
2. Create `crates/vibe-core/src/manifest/change/dialect_identity_cases.rs` exactly:
   ```rust
   //! The delta identity of a dialect change (PROP-082 OPENSPEC-DELTA-IDENTITY).

   use super::*;

   /// The raw text of the MODIFIED block of the opening example of PROP-082
   /// (lines 3 to 15 of its delta spec, LF, no trailing whitespace).
   const SHORTEN_BLOCK: &str = concat!(
       "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 10 minutes without activity.\n", "\n",
       "#### Scenario: Active session is kept\n", "\n",
       "- **WHEN** a request arrives within 10 minutes\n", "- **THEN** the session stays open\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 10 minutes\n", "- **THEN** the session is closed",
   );
   const REMEMBER_BLOCK: &str = "### Requirement: Remember me\nThe system SHALL remember a user for 30 days.\n#### Scenario: Returning user\n- remembered";
   const DOC: &str = "spec://org.acme/auth/openspec/session";

   fn op(id: &str, class: OperationClass, target: &str, base: BasePin) -> Operation {
       Operation {
           id: id.to_string(),
           class,
           target: format!("{DOC}#{target}"),
           parent: None,
           base,
           to_key: None,
           reason: None,
           heir: None,
           payload: None,
       }
   }

   #[test]
   #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-DELTA-IDENTITY")]
   fn dialect_identity_frames_the_edition_values() {
       let a = BasePin::Digest(format!("sha256:{}", "a".repeat(64)));
       let b = BasePin::Digest(format!("sha256:{}", "b".repeat(64)));
       let replace = op("op-replace-617b4267f15a", OperationClass::Replace, "Idle_timeout", a.clone());
       assert_eq!(
           dialect_delta_identity("shorten-idle-timeout", "org.acme/auth", ".", &[DialectPayload { operation: &replace, payload: SHORTEN_BLOCK.as_bytes() }]),
           "sha256:6e7229e823a3ee52ed346abac9d534bcd7dcd34161cfb961d078f169fa6fcc22"
       );
       let mut unpinned = replace.clone();
       unpinned.base = BasePin::Unpinned;
       assert_eq!(
           dialect_delta_identity("shorten-idle-timeout", "org.acme/auth", ".", &[DialectPayload { operation: &unpinned, payload: SHORTEN_BLOCK.as_bytes() }]),
           "sha256:4ebe56e63a1e17a02ccf53c5da9d4b721d3258ce0cd27ce6adf1fa4cec3fa067"
       );
       let mut rename = op("op-rename-617b4267f15a", OperationClass::Rename, "Idle_timeout", a);
       rename.to_key = Some("Session timeout".to_string());
       let mut add = op("op-add-a141df1ee0b8", OperationClass::Add, "Remember_me", BasePin::Absent);
       add.parent = Some(format!("{DOC}#Requirements"));
       let mut remove = op("op-remove-1234aabb2b39", OperationClass::Remove, "Legacy_grace", b);
       remove.reason = Some("Replaced by the idle timeout.".to_string());
       let items = [
           DialectPayload { operation: &remove, payload: b"" },
           DialectPayload { operation: &rename, payload: b"" },
           DialectPayload { operation: &add, payload: REMEMBER_BLOCK.as_bytes() },
       ];
       let expected = "sha256:ac55abc7cc7b3be9a1f49ae5f47e615c5de9cc85c959553198599fcc8271b0b6";
       assert_eq!(dialect_delta_identity("rework", "org.acme/auth", ".", &items), expected);
       let reversed = [items[2], items[1], items[0]];
       assert_eq!(dialect_delta_identity("rework", "org.acme/auth", ".", &reversed), expected);
       assert_eq!(
           dialect_delta_identity("chg-0123456789abcdef0123456789abcdef", "org.fixture/alpha", ".", &[]),
           "sha256:1f70836e575183563ba96de4ec9925f14eb4be59d98287e07814f2d2ec6f6b70"
       );
   }
   ```
3. Run the check (1 passed), then the gates listed above. Commit the Write list together.

**Not in this entry.** Writing `closure.toml` (POLY-WRITEBACK-APPLY-5), reading block text from a source tree (the caller's), any change to `ChangeDelta::identity` or to `identity.rs`, and a status change.

Entries that write `crates/vibe-core/src/manifest/change/pins.rs` or `crates/vibe-core/src/manifest/change/mod.rs` run one after another.
