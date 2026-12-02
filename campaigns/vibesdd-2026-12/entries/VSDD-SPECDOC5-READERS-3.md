# VSDD-SPECDOC5-READERS-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The unit_links cell reports missing and void targets of native Markdown relations without redirecting edges to their heirs.

**Write.** `crates/vibe-check/src/checks/unit_links/tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --lib specdoc5_link_check_twins`

**Depends on.** `VSDD-SPECDOC5-READERS-1`

**Read first.**
- `crates/vibe-check/src/checks/unit_links.rs`: UnitLinksCheck::run, parses and severity mapping.
- `crates/vibe-check/src/checks/unit_links/tests.rs`: SESSION, GROUPED, A, write and expected messages.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: UNIT-LINKS-PARITY.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#UNIT-LINKS-PARITY`. Status: the named facts become impl/done in this entry.

**Decisions already made.**
- The production cell already consumes resolved unit rows; do not add a second Markdown walk or change link resolution. Test the actual cell via UnitLinksCheck.run with a fresh report per form.
- Budget ~75 changed lines. Baseline wc -l, in Write order: 100, 66. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. Add `specdoc5_link_check_twins` in unit_links/tests.rs. Write the XML SESSION fixture and GROUPED to one temp project. In a second project use write(root,GROUPED,None), then create common/SESSION.md under current_specs_root from to_markdown(from_xml(SESSION)). Assert that Markdown contains these two exact void spellings and the @relates line below.
```text
@status:spec/void ref="#Live"
@status:spec/void
@relates:references spec://org.example/demo/common/SESSION#Absent
```
2. Compare each finding of the two runs to the expected sequence in missing_and_void_relations_are_findings: Warning for Renamed with fully resolved A+Live heir, Warning for Removed without heir, Error for Absent; no finding for Live or the invalid-address relation owned by unit_model. Require check ID, message and severity equality, Markdown source path ending common/SESSION.md, no line or fix. Keep the XML assertions independent.
3. Change only the named fact opening tags from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: UNIT-LINKS-PARITY.

**Not in this entry.** Code-to-spec tombstone diagnostics, which are a different inspector.

Entries that write `crates/vibe-check/src/checks/unit_links/tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml` run one after another.
