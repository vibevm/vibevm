# VSDD-SPECDOC5-READERS-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The unit_model cell reports the same ordered structural and relation-address findings for native Markdown as for XML.

**Write.** `crates/vibe-check/src/checks/unit_model.rs`, `crates/vibe-check/src/checks/unit_model/tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --lib specdoc5_model_check_twins`

**Depends on.** `VSDD-SPECDOC5-GRAMMAR-5`

**Read first.**
- `crates/vibe-check/src/checks/unit_model.rs`: documents, document_findings, UnitModelCheck::run.
- `crates/vibe-check/src/checks/unit_model/tests.rs`: project, run, GOOD/BAD, exact five messages.
- `crates/vibe-facts/src/scan.rs::observe_with_policy`, `scan/host.rs::observe` and `scan/declared.rs::observe_source_document`: source policy, effective selection and interpretation/media dispatch.
- `crates/vibe-specdoc/src/unit_model.rs`: unit_rule_violations.
- `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: UNIT-MODEL-CHECK and the five CHECK facts.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#CHECK-UNIT-MODEL-PARITY`, `spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-MODEL-CHECK`. Status: the named facts become impl/done in this entry.

**Decisions already made.**
- Preserve source-relative paths and finding order. Parse failures remain silent in this cell; no new diagnostic codes. Do not expand the walk to installed dependencies or generated boot artifacts.
- Budget ~100 changed lines. Baseline wc -l, in Write order: 83, 118, 66, 162. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. In documents restrict the same host source inventory used by the facts scan to spec documents under current_specs_root. Use observe_package_policy and its effective project source selection *before parsing*. In legacy discovery retain the sorted no-follow .xml/.md native walk excluding mounts and generated boot outputs; for explicit declarations accept only selected vibe-spec files (including effective directory defaults/overrides) with native media application/xml or text/markdown. Dispatch by declared media, not by whether the bytes look like a heading. ExplicitEmpty selects none; never fall back to discovery on empty, ordinary-only or invalid policy. Exclude ordinary CommonMark, opaque, unselected, generated and installed files. Parse XML with from_xml_with(Spec), Markdown with from_markdown. Reuse document_findings unchanged and keep line/fix None.
2. Add `specdoc5_model_check_twins` in unit_model/tests.rs. In independent directories write BAD literally from the test fixture to common/BAD.xml or to_markdown(from_xml(BAD)) to common/BAD.md, then run UnitModelCheck. Compare every (severity, message, line, fix) to the five explicit strings already pinned by bad_units_are_errors_in_unit_then_condition_order and assert the corresponding relative path for every finding. Add malformed Markdown `## Bad {#B kind=typo}` and a duplicate BAD under vibedeps outside specs in both roots; neither contributes findings. Write the following to generated STATIC.md, not an ordinary spec; it must stay ignored.
```markdown
## Loose {#Loose kind=scenario}
```
Repeat in an explicit host with BAD.md selected as text/markdown + vibe-spec and two siblings containing exactly the Loose heading above: one selected text/markdown + commonmark, one unselected. Require the exact same five findings, all for BAD.md, zero for either sibling; with explicit empty sources require none. No generic extension-only walk can pass.
3. Change only the named fact opening tags from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: CHECK-UNIT-MODEL-PARITY; `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: UNIT-MODEL-CHECK.

**Not in this entry.** Checking whether relation targets exist or introducing requirements query dependencies.

Entries that write `crates/vibe-check/src/checks/unit_model.rs`, `crates/vibe-check/src/checks/unit_model/tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
