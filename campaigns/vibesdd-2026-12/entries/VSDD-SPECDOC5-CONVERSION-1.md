# VSDD-SPECDOC5-CONVERSION-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Representable canonical native twins classify ByteStable in both directions; XML outside the Markdown grammar fails closed without conversion output.

**Write.** `crates/vibe-specdoc/src/convert.rs`, `crates/vibe-specdoc/src/convert_tests.rs`, `crates/vibe-specdoc/src/unit_model.rs`, `crates/vibe-specdoc/src/unit_model_tests.rs`, `crates/vibe-specdoc/src/lib.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-specdoc --lib specdoc5_conversion_classes`

**Depends on.** `VSDD-SPECDOC5-SLOTS-FOLD-1`

**Read first.**
- `crates/vibe-specdoc/src/convert.rs`: convert_xml, convert_markdown, classify_projection and its six arguments.
- `crates/vibe-specdoc/src/convert_tests.rs`: three conversion classes and source parse-error tests.
- `crates/vibe-specdoc/src/unit_model_tests.rs`: conversion_to_markdown_refuses_a_document_with_model_attributes.
- `crates/vibe-specdoc/src/unit_model.rs`: MARKDOWN_HAS_NO_UNIT_MODEL and UNSUPPORTED_TARGET_FORMAT.
- `crates/vibe-specdoc/src/xml_relates_tests.rs`: WITH_MODEL and its projection.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: CONVERSION-LOSSLESS.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#CONVERSION-LOSSLESS`, `spec://org.vibevm.core/vibevm/common/PROP-090#PROJECTION-CARRIES-MODEL`, `spec://org.vibevm.core/vibevm/common/PROP-078#PROJECTION-READ-KEEPS-WORKING`. Promote the three only after the positive projection and negative conversion cases below and the approved representability wording agree.

**Decisions already made.**
- Remove the old refusal constant only after its two workspace consumers are gone. Keep the unsupported-target-format code for other genuinely unsupported targets. No change to public convert/convert_with/classifier shape or one-way Doc block semantics.
- Budget ~130 changed lines. Baseline wc -l, in Write order: 261, 268, 157, 102, 207, 66, 162. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. Remove the blanket has_model_attributes early return in convert_xml plus its stale imports, MARKDOWN_HAS_NO_UNIT_MODEL declaration and lib.rs re-export. Keep source parse via `?`, emitted target reparsing and classify_projection (IR inequality before bytes, diff only for equal IR). Keep has_model_attributes and UNSUPPORTED_TARGET_FORMAT public. In unit_model_tests replace the refusal regression with ByteStable checks for both existing converter entry points; remove stale imports. Update public Rustdoc for `convert_with`, `UNSUPPORTED_TARGET_FORMAT` and `has_model_attributes`: the predicate detects attributes, it does not mean refusal. Native representability is decided by reverse projection, not canonical input bytes alone; preserve the distinct one-way Doc rule. For XML→Markdown refuse a space anywhere in a heading ID (including nested sections and title), emitted Markdown parse failure or any divergent reverse projection: return `Ok(Conversion::IrDivergent { detail })` with `unsupported-target-format:` prefix and no output. Use the existing classifier, qualifying divergence on this direction without relabeling source errors, ordinary spelling loss, or unrelated ToXml errors.
2. Add `specdoc5_conversion_classes` to convert_tests. Use this canonical fixture (two LF after final body line) and its independent XML twin (named R, title R, `<p>@status:literal</p>`, kind/key/single space-joined XML label and status preceding relates). Use the XML literal below (one LF after closing spec). Assert exact output bytes both directions, including duplicate labels, no diff. Assert equal unit digests; compare XML re-emission to input.
```markdown
## R {#R kind=req key="K" label="a:b" label="a:b"}
@status:spec/done
@relates:serves spec://org.demo/p/D#R

\@status:literal
```
```xml
<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <R title="R" kind="req" key="K" label="a:b a:b">
    <status stage="spec" state="done"/>
    <relates verb="serves" ref="spec://org.demo/p/D#R"/>
    <p>@status:literal</p>
  </R>
</spec>
```
Insert `<!--note-->` before R in XML and switch stage/state shorthand to its point in Markdown; expect IrStableLoss with diff containing the deleted old spelling in each case. Change kind to `unknown` in source Markdown: Err at line 1, not IrDivergent. Keep existing synthetic unequal-IR classifier regression; never classify altered model fields as mere spelling loss.
For the independent native XML R paragraph `## Fake {#Fake}` from GRAMMAR-5, call `convert(to_xml(parsed_native), ToMarkdown)` and assert ByteStable, the escaped literal line, exactly one paragraph, no phantom heading, and equal XML/Markdown parent digest. Assert both projection loaders for that XML preserve the pivot. Separately canonicalize the two GRAMMAR-2 collision inputs; for ID `R kind=req` with no kind require IrDivergent with `unsupported-target-format:` and no output from convert and convert_with(Spec); for ID `R` with kind `req` require ByteStable and exact reparse. Keep the synthetic mismatching-IR regression and exercise another real unrepresentable XML paragraph (`<p>```</p>` parses back as fence syntax) to prove the guard is not an ID-only special case.
3. Align CONVERSION-LOSSLESS, PROJECTION-CARRIES-MODEL and PROJECTION-READ-KEEPS-WORKING with the approved representable subset and fail-closed conversion; the raw infallible emitter is not a migration verdict, and facts read native XML directly. Promote those three only when the independent checks above pass; do not promote the unrestricted baseline wording.

**Not in this entry.** Changing the workspace refusal ABI, public Conversion variants, or claiming the XML documentation genre is reversible.

Entries that write `crates/vibe-specdoc/src/convert.rs`, `crates/vibe-specdoc/src/convert_tests.rs`, `crates/vibe-specdoc/src/unit_model.rs`, `crates/vibe-specdoc/src/unit_model_tests.rs`, `crates/vibe-specdoc/src/lib.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
