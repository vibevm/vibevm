# VSDD-SPECDOC5-GRAMMAR-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** XML sections retain ordered duplicate labels in a single attribute without changing any zero- or one-label unit digest.

**Write.** `crates/vibe-specdoc/src/doc.rs`, `crates/vibe-specdoc/src/xml_support.rs`, `crates/vibe-specdoc/src/xml_out.rs`, `crates/vibe-specdoc/src/unit_model.rs`, `crates/vibe-specdoc/src/unit_model_tests.rs`, `crates/vibe-specdoc/src/xml_model_tests.rs`, `crates/vibe-specdoc/src/unit_digest_tests.rs`, `crates/vibe-specdoc/src/md_in.rs`, `crates/vibe-specdoc/src/md_in/markers.rs`, `crates/vibe-specdoc/src/md_attrs.rs`, `crates/vibe-specdoc/src/md_out.rs`, `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-dialect/src/openspec/baseline.rs`, `crates/vibe-dialect/src/speckit/body.rs`, `crates/vibe-facts/src/units.rs`, `crates/vibe-facts/src/scan_units_tests.rs`, `crates/vibe-requirements/src/change/fold/effect.rs`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-specdoc --lib specdoc5_xml_label_vectors && cargo check --tests -p vibe-dialect -p vibe-facts -p vibe-requirements && bash tools/cargo-test-ran.sh -p vibe-facts --lib specdoc5_report_first_label`

**Depends on.** none

**Read first.**
- `crates/vibe-specdoc/src/doc.rs`: Section and its Default derive.
- `crates/vibe-specdoc/src/xml_support.rs`: take_model_attrs, decode_attrs.
- `crates/vibe-specdoc/src/xml_out.rs`: section and section_bytes.
- `crates/vibe-specdoc/src/xml_model_tests.rs`: one, assert_refusal, both vocabularies.
- `crates/vibe-specdoc/src/unit_digest_tests.rs`: independent historical vectors.
- `crates/vibe-specdoc/src/md_in.rs`: strip_marker through shorthand_spellings.
- `crates/vibe-dialect/src/speckit/body.rs`: two Section construction sites, distinct scalar head model.
- `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: SECTION-ATTRIBUTES-XML through UNIT-DIGEST.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-FIELDS`, `spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-ATTRIBUTES-XML`, `spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-ATTRIBUTE-ORDER`, `spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-DIGEST`, `spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-UNIT-MEMBERS`. Status: these five facts become impl/done in this entry; PROP-090#SECTION-LABEL-LIST remains spec/done pending the cross-surface CLI proof.

**Decisions already made.**
- Change only `doc::Section.label` to `pub label: Vec<String>`. API migrations in dependent crates are part of the type change, not new report fields. No change to digest domain, nesting or whitespace.
- Size budget: ~320 changed lines including moved lines. Baseline wc -l (same order as Write, new = 0): 586, 313, 490, 157, 102, 202, 93, 592, 0, 0, 526, 207, 363, 277, 203, 166, 226, 162. Keep src files under 600. New files start with specmark::scope!; public functions carry #[spec(implements = fact URI)] using the exact fact URI above. No production unwrap/expect in gated crates; compiled doctests on public lib.rs items and public traits; cargo fmt and clippy -D warnings. Lead alone regenerates specmap.json.

**Tests and steps.**
1. In xml_support add `pub(crate) fn xml_labels(value: Option<&str>) -> Result<Vec<String>, &str>` using `std::result::Result` explicitly. Absence returns empty; reject empty or edge-space values, split on interior ASCII space, ignore empty interior separators, reject invalid tokens with is_unit_label. Keep the existing XML error naming the entire original value, including the `speckit:user story` test. In take_model_attrs return `(Option<UnitKind>, Option<String>, Vec<String>)`; leave no-id and duplicate XML attribute rejection intact. In xml_out::section omit empty lists and use `s.label.join(" ")` in its existing slot before when.
2. In unit_model use `!section.label.is_empty()`; in xml_model_tests, unit_model_tests and unit_digest_tests migrate only Section literals, assignments and assertions to vector form. Openspec purpose assignment becomes a singleton; in both speckit/body Section literals collect `head.label.iter().cloned()` (or `item.head.label.iter().cloned()`). In collect_section in facts/units use `section.label.first().cloned()`; do not change AuthoredUnit. In fold/effect use `section.label.clear()` at the existing clear. Preserve all defaulted Section constructors.
3. Split existing marker stripper helpers (`strip_marker`, `strip_requirements`, `shorthand_spellings`) to `md_in/markers.rs` with parent visibility on the two imported by md_in; move MarkerForm import there and replace the old next().unwrap() in strip_requirements with next().map_or(0,char::len_utf8). Keep Adapter, nest and map paths stable. Start the private md_attrs module (declare it in lib.rs) with the HEADING-BRACE-BLOCK-GRAMMAR scope and `pub(crate) fn heading_suffix(s: &Section) -> String` returning the existing space-prefixed bare anchor or an empty string. In md_out::section_md append its return value in place of the old id-only format call; root title unchanged. No change to parse results from this split.
4. Add `specdoc5_xml_label_vectors` in xml_model_tests. Feed `one()` these exact elements in order:
```xml
<R title="R"/>
<R title="R" label="a:b"/>
<R title="R" label="a:b c:d"/>
<R title="R" label="a:b a:b"/>
```
Assert the four lists, omission vs one attribute, same-form reparse, and full named versus generic element order (use id `1-r` for generic). Check zero and one digest against `sha256:82786275a582e32e92bdc6c110d8220f2b9007655eb84d2a70118c9bb524eb27` and `sha256:0fea43e7c2430f6b455fc403e6dddc04bf508c85238606f88f424935e45773b5`. Changing label order or multiplicity must change digest. Do not update the older parent/child digest vectors.
Add `specdoc5_report_first_label` in scan_units_tests. Observe XML with `label="a:b c:d a:b"` and an unlabeled sibling in a legacy host; assert the two scalar `AuthoredUnit.label` values are `Some("a:b")` and `None` (the report’s first-label/null contract). Do not add a serializer to AuthoredUnit.
5. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change only the status attributes of the five named fact opening tags from `spec/done` to `impl/done`.

**Not in this entry.** Markdown attribute syntax, CLI construction and widening the scalar units-report wire member.

Entries that write `crates/vibe-specdoc/src/doc.rs`, `crates/vibe-specdoc/src/xml_support.rs`, `crates/vibe-specdoc/src/xml_out.rs`, `crates/vibe-specdoc/src/unit_model.rs`, `crates/vibe-specdoc/src/unit_model_tests.rs`, `crates/vibe-specdoc/src/xml_model_tests.rs`, `crates/vibe-specdoc/src/unit_digest_tests.rs`, `crates/vibe-specdoc/src/md_in.rs`, `crates/vibe-specdoc/src/md_in/markers.rs`, `crates/vibe-specdoc/src/md_attrs.rs`, `crates/vibe-specdoc/src/md_out.rs`, `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-dialect/src/openspec/baseline.rs`, `crates/vibe-dialect/src/speckit/body.rs`, `crates/vibe-facts/src/units.rs`, `crates/vibe-facts/src/scan_units_tests.rs`, `crates/vibe-requirements/src/change/fold/effect.rs`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
