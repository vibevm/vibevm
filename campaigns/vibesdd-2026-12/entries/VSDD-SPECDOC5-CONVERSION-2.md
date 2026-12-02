# VSDD-SPECDOC5-CONVERSION-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Repeated CLI labels keep their order and multiplicity through XML payload publication, Markdown projection and unit digest.

**Write.** `crates/vibe-cli/tests/cli_specdoc5_labels.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_specdoc5_labels specdoc5_cli_label_matrix`

**Depends on.** `VSDD-SPECDOC5-CONVERSION-1`, `VSDD-FOUNDATION-CHANGE-OP`

**Read first.**
- `crates/vibe-cli/tests/cli_change_new.rs`: ChangeWorld::installed and new_change.
- `crates/vibe-cli/tests/change_support/mod.rs`: ID, vibe(args), change_dir and its UserScratch.
- `crates/vibe-specdoc/src/xml_model_tests.rs`: label vectors.
- `crates/vibe-specdoc/src/convert.rs`: ByteStable output.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: SECTION-LABEL-LIST, LABEL-REPEATABLE.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#SECTION-LABEL-LIST`, `spec://org.vibevm.core/vibevm/common/PROP-090#LABEL-REPEATABLE`. Status: the named facts become impl/done in this entry.

**Decisions already made.**
- Use an existing bound change fixture so testing labels does not depend on default group/local change setup. No change to author command or pivot type in this packet.
- Budget ~100 changed lines. Baseline wc -l, in Write order: new, 66. Keep Rust src files below 600 lines; scope new test files with specmark::scope! at the tested fact plus a verifies edge on the test. Public functions use #[spec(implements = fact URI)]; compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. Create test module with `mod common; mod change_support;` and import ChangeWorld, ID. For each of four label vectors use a fresh ChangeWorld::installed() and new_change(). Call w.vibe with the following argument words (ID is change_support::ID); append zero, one, two distinct or two identical `--label` pairs. No pin or availability check is needed.
```text
--json change op add --change eu-payouts --target spec://org.consumer/demo/common/D#R --parent spec://org.consumer/demo/common/D --title R --kind req
```
Rows in order: `[]`, `[a:b]`, `[a:b,c:d]`, `[a:b,a:b]`.
2. In `specdoc5_cli_label_matrix` require success, parse stdout JSON, use operation.payload under w.change_dir(ID) and validate the printed operation.id against its stem. Parse the actual payload; independently check absent or exactly one XML label attribute with the expected joined text and Section.label equal to the flags. Convert payload to Markdown, compare the exact repeated label tokens in the canonical heading, reparse and compare sections and unit_digest. Assert no-label vs singleton and distinct vs duplicate yield different digest, not a hash of the source file.
3. Change only the named fact opening tags from `status="spec/done"` to `status="impl/done"`: `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: SECTION-LABEL-LIST, LABEL-REPEATABLE.

**Not in this entry.** Changing command signatures or broadening the units-report label member.

Entries that write `crates/vibe-cli/tests/cli_specdoc5_labels.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml` run one after another.
