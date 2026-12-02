# VSDD-SPECDOC5-CONVERSION-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The host map gives native XML and Markdown twins identical unit URIs, void identities, heir addresses and incoming edge targets.

**Write.** `crates/vibe-trace/src/relations_host_tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-trace --lib specdoc5_host_twin_contract`

**Depends on.** `VSDD-SPECDOC5-CONVERSION-1`, `VSDD-SPECDOC5-READERS-5`, `VSDD-INSPECTORS-TOMBSTONE-CODE`

**Read first.**
- `crates/vibe-trace/src/relations_host_tests.rs`: host_tree and specdoc5_host_heading_edge fixture.
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec/lines.rs`: parse_heading and fence_mask only (READERS-5); the vendor lines.rs mirrors these, not status decoding.
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec.rs`: parse_units_with owns heading-owned status decoding after INSPECTORS-TOMBSTONE-CODE-3.
- `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec.rs`: parse_units_with, its heading-owned status decoder and SpecUnit construction in the compiled engine.
- `crates/vibe-trace/src/docscan.rs`: host_map.
- `crates/vibe-specdoc/src/md_attrs.rs`: the pure heading, relation and status parser/renderer.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: READER-PARITY and MD-ATTRS-ONE-MODULE.
- `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: ENGINE-TOLERANCE.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#READER-PARITY`, `spec://org.vibevm.core/vibevm/common/PROP-090#MD-ATTRS-ONE-MODULE`, `spec://org.vibevm.core/vibevm/common/PROP-078#ENGINE-TOLERANCE`. Status: the named facts become impl/done in this entry.

**Decisions already made.**
- Final integration proof follows the tombstone inspector, which itself follows READERS. Compare semantic projections, not source spans or content hashes. The underlying optional tombstone object distinguishes absent/live from heirless void.
- Budget ~145 changed lines. Baseline wc -l, in Write order: 299, 66, 162. Keep Rust src files below 600 lines; scope new test files with specmark::scope! at the tested fact plus a verifies edge on the test. Public functions use #[spec(implements = fact URI)]; compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. Create two host_tree temp roots with namespace org.example/demo. Keep existing code edge to D#req-r; replace D.md in the first with the following and D.xml (remove the precreated D.md) in the second with the equivalent four named XML sections, same contents including ordered relations and fence. Use `<status stage="spec" state="void" ref="#New"/>` on req-r, `<status stage="impl" state="void"/>` on Gone, and the full ref on Away. XML encodes both labels in one attribute, the quotes in the key as &quot;. No doc title in either.
~~~~markdown
## Old {#req-r kind=req key="Old \"rule\" {#trap}" label="a:b" label="a:b"}
@status:spec/void ref="#New"
@relates:references spec://org.example/demo/D#New

## Gone {#Gone key="gone"}
@status:impl/void

## Away {#Away}
@status:impl/void ref="spec://org.example/elsewhere/D#Far"

## New {#New kind=req}

```md
## Fake {#Fake}
@status:spec/void
```
~~~~
2. In `specdoc5_host_twin_contract` use Config::load and docscan::host_map separately. Compare the sorted list of (unit.uri, tombstone JSON presence/value) from both maps against four literal anchors req-r/Gone/Away/New with respectively full heir `spec://org.example/demo/D#New`, `{}`, full heir `spec://org.example/elsewhere/D#Far`, and no tombstone. Compare actual verifies edges by (fromSymbol,uri): the original req-r URI, never New. No Fake/trap unit; no xml-dialect or invalid-anchor warning. The inspector warning must name the original URI and the full heir in both maps. Keep the specdoc pivot/digest twin assertions from the prerequisite checks.
3. Change only the named fact opening tags from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: READER-PARITY, MD-ATTRS-ONE-MODULE; `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: ENGINE-TOLERANCE.

**Not in this entry.** Reimplementing either scanner or relaxing XML dialect validation.

Entries that write `crates/vibe-trace/src/relations_host_tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
