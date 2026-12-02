# VSDD-SPECDOC5-READERS-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Legacy and declared source observations report identical native kinded rows and unit digests from equivalent XML and Markdown without duplicate XML rows.

**Write.** `crates/vibe-facts/src/scan_units_tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-facts --lib specdoc5_native_observation_twins`

**Depends on.** `VSDD-SPECDOC5-GRAMMAR-5`

**Read first.**
- `crates/vibe-facts/src/scan.rs`: observe_with_policy and duplicate full fact address guard.
- `crates/vibe-facts/src/scan/declared.rs`: parse_native_document and declared reader dispatch.
- `crates/vibe-facts/src/scan/installed.rs`: row media, logical source path and shared parser.
- `crates/vibe-facts/src/report.rs`: authored_facts and collect_section.
- `crates/vibe-facts/src/units.rs`: collect_units, origin, parent, digest and first-label projection.
- `crates/vibe-facts/src/scan_units_tests.rs`: write_spec, spec_rel, find and declared fixture.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: FACTS-SCAN-PARITY.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#FACTS-SCAN-PARITY`, `spec://org.vibevm.core/vibevm/common/PROP-078#KINDED-SECTIONS-READ-XML-DIRECTLY`, `spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-SOURCES`. Status: the named facts become impl/done in this entry.

**Decisions already made.**
- Use the already-held source text, one native parsed model per document. Requirements include req and principle, not scenario; units include all three. Keep declared ordinary/raw readers inert and preserve source identity, original witnesses, order and provenance. Do not equate raw XML and Markdown file hashes.
- Budget ~200 changed lines. Baseline wc -l, in Write order: 166, 66, 162. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. GRAMMAR-7 already cut over the legacy scan before heading emission. Verify it reads XML with from_xml and Markdown with from_markdown and traverses each authoritative pivot once per collection; do not reintroduce a projection, row append, or second parse.
2. Keep the existing declared media/vocabulary dispatch in parse_native_document: from_xml_with(text,vocabulary) for application/xml, from_markdown(text) for native text/markdown. Host and installed routes already use it. Do not infer media from suffix or parse ordinary CommonMark here. The declared XML tree remains authoritative even if its raw Markdown projection is divergent.
3. Add `specdoc5_native_observation_twins` to scan_units_tests. Test in separate roots, same coordinate org.example/demo and path stem common/DOC; build XML twin from literal Markdown below and assert independent expected addresses/statuses rather than only comparing reports. For each of legacy host, declared host and package-source observation, use write_spec/spec_rel and the existing per-media source row pattern. Test Markdown-only file, XML-only file, and inert declared commonmark decoy. Compare sorted row addresses, status and requirement presence, unit kind/key/first label, parent, relations, unit_digest and origin None; separately assert original source paths/witnesses with actual suffix. Expect R/P (and leaf F) as facts, never child S as requirement, no duplicate; unit R/S/P digests match across forms.
```markdown
## Rule {#R kind=req key="Rule" label="a:b" label="c:d"}
@status:spec/done
@relates:refines spec://org.example/demo/common/DOC#P

@fact:F A clause.

### Example {#S kind=scenario}

## Principle {#P kind=principle}
```
Independently author an XML-only req R with `<p>## Fake {#Fake}</p>` and its literal escaped Markdown twin. For legacy and declared sources assert exactly one R requirement and one R unit, no Fake row/unit and R.digest == unit_digest of R from the original XML. On the XML routes also check a generic section with ID `R kind=req`, absent kind: its original ID and digest survive, and no spurious R requirement appears. A projected scan cannot pass this last assertion.
4. Align FACTS-SCAN-PARITY and KINDED-SECTIONS-READ-XML-DIRECTLY with the Stage G direct native XML/Markdown dispatch. Change the named fact opening tags from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: FACTS-SCAN-PARITY; `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: KINDED-SECTIONS-READ-XML-DIRECTLY, UNITS-SOURCES.

**Not in this entry.** Reading dialect mirrors as authored sources, changing report schemas or applying this rule to arbitrary CommonMark.

Entries that write `crates/vibe-facts/src/scan_units_tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
