# VSDD-INSPECTORS-TOMBSTONE-CODE-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** XML section tombstones carry their declaring document’s full successor address or an empty object.

**Write.** `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec.rs`, `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/xmlspec.rs`, `crates/vibe-trace/tests/tombstone_xml.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-trace --test tombstone_xml xml_void_sections_keep_original_ids`

**Depends on.** `VSDD-INSPECTORS-TOMBSTONE-CODE-1`

**Read first.**
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec/doc.rs`: section reads status_element as first child.
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec.rs`: XStatus, XSection and section/unit builder.
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/generated/specmap/mod.rs`: SpecUnit.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TOMBSTONE-FIELD`. Leave statuses unchanged.

**Decisions already made.**
- The XML parser already retains stage, state and r#ref; PROP names its parse site, but only the projection in xmlspec.rs needs editing. Never change contentHash or the existing planned/disputed status field.
- Planning wc -l, in Write order: 434, 434, new. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. At the section-only push of self.unit, construct the mutable SpecUnit first. If s.status has stage spec or impl and state void, construct generated Tombstone with the optional ref; fragment starts with # and is appended to the URI prefix before #, otherwise copy the full ref verbatim. Attach using the generated field type; preserve the original anchor and URI.
2. Mirror the source edit into host vendor; title, ordinary block facts and live rows keep tombstone None.
3. In the named test `xml_void_sections_keep_original_ids` use this literal fixture:
~~~~text
<spec xmlns="https://vibevm.org/spec/1">
<title id="root">D</title>
<Old title="Old"><status stage="spec" state="void" ref="#New"/></Old>
<Gone title="Gone"><status stage="impl" state="void"/></Gone>
<New title="New"/>
</spec>
~~~~
Call specmap_core::xmlspec::parse_units on D.xml with org.acme/auth. Old has heir spec://org.acme/auth/D#New, Gone serializes an empty object, New omits it. Repeat with ref spec://org.other/pkg/B#Next and check it remains unchanged. Run the Check above.

**Not in this entry.** Markdown and edge joining.

Entries that write `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec.rs`, `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/xmlspec.rs` run one after another.
