# VSDD-INSPECTORS-TOMBSTONE-CODE-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The host map scanner gives equivalent XML and specdoc/5 Markdown void sections the same IDs and tombstone values.

**Write.** `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec.rs`, `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec.rs`, `crates/vibe-trace/tests/tombstone_parity.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-trace --test tombstone_parity host_xml_md_void_parity`

**Depends on.** `VSDD-INSPECTORS-TOMBSTONE-CODE-2`, `VSDD-SPECDOC5-READERS`

**Read first.**
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec.rs`: parse_units_with and fence_mask.
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec/lines.rs`: parse_heading.
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec.rs`: parse_units.
- `crates/vibe-trace/src/relations_host_tests.rs`: host_tree fixture.
- `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`: CODE-EDGE-TOMBSTONE-FIELD.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TOMBSTONE-FIELD`. Status: `PROP-089#CODE-EDGE-TOMBSTONE-FIELD` become impl/done in this entry.

**Decisions already made.**
- Use the already implemented specdoc/5 ID-only heading adapter from VSDD-SPECDOC5-READERS. Both copies of mdspec/lines.rs are read-only here. Do not assign new meanings to SpecUnit.kind.
- Planning wc -l, in Write order: 431, 431, new, 47. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. In mdspec.rs::parse_units_with consume the existing (level, heading, anchor) tuple without editing parse_heading. Keep fence_mask protection and the existing anchor validator. Parse the heading-owned first standalone status (short @status or self-closing XML spelling); inspect stage/state/ref, not inline facts, escaped body lines, or a child heading’s status. Expand # against the declaring URI as in XML; retain full ref and the heirless object.
2. Mirror canonical edits into the host vendor and call docscan::host_map separately on two temp roots using matching specmap.toml as in host_tree. Use D.md below and D.xml from the XML fixture: <Old title="Old"><status stage="spec" state="void" ref="#New"/></Old>, <Gone title="Gone"><status stage="impl" state="void"/></Gone>, <New title="New"/> below root title D. Compare sorted URI/tombstone pairs, not line or content hashes.
3. In the named test `host_xml_md_void_parity` use this literal fixture:
~~~~text
# D {#root}
## Old {#Old key="Old name"}
@status:spec/void ref="#New"
## Gone {#Gone}
<status stage="impl" state="void"/>
## New {#New kind=req}
```md
## Fake {#Fake}
@status:spec/void
```
~~~~
Both host scans yield Old→spec://org.acme/auth/D#New, Gone→{}, New live and no Fake. Repeat with full cross-coordinate heir and with an attribute containing a literal {#. Run the Check above.
4. For `PROP-089#CODE-EDGE-TOMBSTONE-FIELD`, change only each named opening fact tag’s `status="spec/done"` to `status="impl/done"` in its Write PROP.

**Not in this entry.** Changing the XML parser, host specdoc grammar or legacy map schema number.

Entries that write `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec.rs`, `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml` run one after another.
