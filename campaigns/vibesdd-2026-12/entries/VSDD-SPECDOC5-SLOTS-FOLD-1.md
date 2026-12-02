# VSDD-SPECDOC5-SLOTS-FOLD-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Both slot transformation paths emit native Markdown only when re-reading their emitted bytes preserves the post-overlay pivot.

**Write.** `crates/vibe-workspace/src/vibedeps/derived.rs`, `crates/vibe-workspace/src/vibedeps/derived/declared.rs`, `crates/vibe-workspace/src/vibedeps/derived/a3_tests.rs`, `crates/vibe-workspace/src/vibedeps/tests_unit_model.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib specdoc5_native_slot_ir_guard`

**Depends on.** `VSDD-SPECDOC5-GRAMMAR-6`

**Read first.**
- `crates/vibe-workspace/src/vibedeps/derived.rs`: transform_file after apply_overlay.
- `crates/vibe-workspace/src/vibedeps/derived/declared.rs`: prepare, target/media match and one-way VibeDoc refusal.
- `crates/vibe-workspace/src/vibedeps/derived/a3_tests.rs`: row, source, write, install, slot, snapshot.
- `crates/vibe-workspace/src/vibedeps/tests_unit_model.rs`: check_slot_formats, KINDED, RELATED and both old refusals.
- `crates/vibe-specdoc/src/doc.rs`: Section and SpecDoc.
- `crates/vibe-specdoc/src/md_out.rs`: one-way documentation blocks.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: SLOTS-MARKDOWN-HOLD-SPECDOC5.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#SLOTS-MARKDOWN-HOLD-SPECDOC5`. No status change; the lowered-tree half is delivered by SLOTS-FOLD-2.

**Decisions already made.**
- Use a single post-overlay equality guard on both emitted outputs, not the source byte-loss classification. Preserve upstream declared VibeDoc one-way genre policy and existing prepared slot transaction. This is the native-document portion only; full status flip belongs to SLOTS-FOLD-2.
- Budget ~130 changed lines. Baseline wc -l, in Write order: 569, 285, 317, 111. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. In derived.rs define `fn checked_markdown(doc: &SpecDoc, path: &Path) -> Result<String, WorkspaceError>`; emit once, compare from_markdown(output).as_ref().ok() with Some(doc). For a legacy space-containing heading ID (including title/descendants), mismatch or parse error return WorkspaceError::SpecMaterialization with the given path and reason `unsupported-target-format: the document form cannot carry the result; violates REQ spec://org.vibevm.core/vibevm/common/PROP-090#SLOTS-MARKDOWN-HOLD-SPECDOC5 ; fix: keep this document in XML`. Return the original emitted String on success.
2. In transform_file replace the unconditional model-attributes branch and the Markdown emitter with checked_markdown(&doc,source); in declared::prepare do the same via super::checked_markdown(&doc,relative). Leave mixed, same-media copies, converted disposition, overlay, reserved path and collision branches unchanged. Neither path now references MARKDOWN_HAS_NO_UNIT_MODEL.
3. Add `specdoc5_native_slot_ir_guard` to a3_tests::cases. In two source roots, legacy and declared using the complete relative path `vibevm/vibespecs/common/R.xml` on both routes, with a row for that path as application/xml vibe-spec, install Markdown and assert common/R.md reparses equal to the XML (including both labels) and the original XML did not change. Use this source:
```xml
<spec xmlns="https://vibevm.org/spec/1"><R title="R" kind="req" label="a:b c:d"><relates verb="serves" ref="spec://org.a3/sample/common/R#R"/></R></spec>
```
Exercise the guard directly with a one-way pivot parsed as Vocabulary::Doc containing `<note kind="tip">Tip.</note>`; assert the unsupported-target-format error only; this pure function cannot prove nonpublication. Keep the separate declared Doc regression. Then on each route (legacy and declared vibe-spec XML), install a valid source into an existing slot as Xml, snapshot the complete slot (record and data) and destination tree, replace the source XML with valid `<spec xmlns="https://vibevm.org/spec/1"><section id="R kind=req" title="Rule"/></spec>`, then request Markdown materialisation at the same coordinate so the format change forces preparation. Require SpecMaterialization with the exact guard reason and offending XML path; compare the entire destination file map and slot bytes to the snapshots. Repeat failing Markdown install into an empty destination and assert identical empty snapshot and `!slot(root).exists()`. The source must parse as native Spec; neither the VibeDoc policy nor invalid XML may satisfy this check.
4. Update tests_unit_model::check_slot_formats to read relative.with_extension("md") in the installed Markdown slot, compare parsed output with from_xml(xml) and retain the independent XML-byte assertion. Remove the obsolete error_path parameter from both callers, rename the two old refusal tests to describe successful materialisation; retain undeclared KINDED and declared RELATED fixtures.

**Not in this entry.** Lifting the dialect-row refusal, retiring the specdoc constant, or changing mixed slots.

Entries that write `crates/vibe-workspace/src/vibedeps/derived.rs`, `crates/vibe-workspace/src/vibedeps/derived/declared.rs`, `crates/vibe-workspace/src/vibedeps/derived/a3_tests.rs`, `crates/vibe-workspace/src/vibedeps/tests_unit_model.rs` run one after another.
