# VSDD-SPECDOC5-SLOTS-FOLD-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A Markdown dependency slot keeps dialect sources and the lowered XML tree while transforming only native documents to specdoc/5.

**Write.** `crates/vibe-workspace/src/vibedeps/derived/dialect.rs`, `crates/vibe-workspace/src/vibedeps/derived/dialect_tests.rs`, `crates/vibe-workspace/src/vibedeps/tests_dialect.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib specdoc5_markdown_dialect_slot`

**Depends on.** `VSDD-SPECDOC5-SLOTS-FOLD-1`, `VSDD-SPECDOC5-CONVERSION-1`

**Read first.**
- `crates/vibe-workspace/src/vibedeps/derived/dialect.rs`: lower_slot, carried mirror and currency.
- `crates/vibe-workspace/src/vibedeps/derived/dialect_tests.rs`: an_unread_edition_and_a_markdown_slot_refuse.
- `crates/vibe-workspace/src/vibedeps/tests_dialect.rs`: source, write, materialise, rows, lowered_rows, assert_tree, stale mirror.
- `crates/vibe-workspace/src/vibedeps/derived/materialise.rs`: finite preparation before publication.
- `crates/vibe-dialect/src/tree.rs`: render_tree and converter_recipe.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: LOWERED-MANIFEST, MARKDOWN-TARGET-REFUSES.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: SLOTS-MARKDOWN-HOLD-SPECDOC5.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#SLOTS-MARKDOWN-HOLD-SPECDOC5`, `spec://org.vibevm.core/vibevm/common/PROP-081#MARKDOWN-TARGET-REFUSES`, `spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST`, `spec://org.vibevm.core/vibevm/common/PROP-078#MARKDOWN-FORM-UNSUPPORTED`. Status: `PROP-090#SLOTS-MARKDOWN-HOLD-SPECDOC5`, `PROP-081#MARKDOWN-TARGET-REFUSES`, `PROP-081#LOWERED-MANIFEST`, `PROP-078#MARKDOWN-FORM-UNSUPPORTED` become impl/done in this entry.

**Decisions already made.**
- Retain the lower_slot signature but rename its no-longer-used spec_format parameter `_spec_format`. Lowered docs are always XML. Keep carried-mirror verification, collision handling, conversion dispositions, edition refusals and install-time adoption overlays exactly where they are.
- Budget ~140 changed lines. Baseline wc -l, in Write order: 233, 182, 254, 66, 586, 162. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. Remove only the early `spec_format == SpecFormat::Markdown` refusal in lower_slot. Keep lower/validate/render for every dialect row. In dialect_tests replace its Markdown-negative assertion with equality of rendered output paths/bytes vs Xml; retain the unknown-edition and plain-package cases. In tests_dialect remove only obsolete Markdown refusal from the carried-mirror test, replacing it with assert_tree and absence of stale.xml also in Markdown.
2. Add `specdoc5_markdown_dialect_slot` in tests_dialect. For source(empty extra) and source(the explicit native A.xml descriptor from a_declared_package_lowers_beside_its_native_sources), add native common/A.xml below and materialise Xml and Markdown in separate roots. Use assert_tree and lowered_rows for both; compare lowered XML and LOWERED.toml byte-for-byte, require its converter_recipe line exactly as shown, verify dialect source unchanged and Copied, no lowered .md, native A.md Converted with original A.xml as source, and equivalent pivot. Check author source still holds A.xml, not A.md.
```xml
<spec xmlns="https://vibevm.org/spec/1"><A title="A" kind="req" label="a:b c:d"><status stage="spec" state="done"/><relates verb="serves" ref="spec://org.acme/session-policy/common/A#A"/></A></spec>
```
```toml
converter_recipe = "specdoc/5"
```
3. Before promotion align SLOTS-MARKDOWN-HOLD-SPECDOC5 and MARKDOWN-TARGET-REFUSES with the tested native refusal: remove the claim that no reader can produce it; the SLOTS-FOLD-1 legacy space-ID fixture reaches preparation on both routes. Attributes alone are not a refusal. Change the named fact opening tags from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: SLOTS-MARKDOWN-HOLD-SPECDOC5; `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: MARKDOWN-TARGET-REFUSES, LOWERED-MANIFEST; `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: MARKDOWN-FORM-UNSUPPORTED.

**Not in this entry.** Lowering at query time from installed sources, overlaying lowered XML or making Markdown the lowering output.

Entries that write `crates/vibe-workspace/src/vibedeps/derived/dialect.rs`, `crates/vibe-workspace/src/vibedeps/derived/dialect_tests.rs`, `crates/vibe-workspace/src/vibedeps/tests_dialect.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
