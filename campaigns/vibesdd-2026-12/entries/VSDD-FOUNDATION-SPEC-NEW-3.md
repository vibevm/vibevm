# VSDD-FOUNDATION-SPEC-NEW-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The same spec new command creates canonical specdoc/5 Markdown and refuses XML twins in either direction.

**Write.** `crates/vibe-cli/src/commands/spec/new.rs`, `crates/vibe-cli/tests/foundation_spec_new.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test foundation_spec_new foundation_new_markdown && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe foundation_new_transaction && bash tools/cargo-test-ran.sh -p vibe-safefs --lib foundation_staged_publication`

**Depends on.** `VSDD-FOUNDATION-SPEC-NEW-2`, `VSDD-SPECDOC5-GRAMMAR`

**Read first.**
- `crates/vibe-cli/src/commands/spec/new.rs`: spec new report and emit.
- `crates/vibe-specdoc/src/md_out.rs`: to_markdown.
- `crates/vibe-specdoc/src/md_in.rs`: from_markdown.
- `crates/vibe-cli/tests/foundation_spec_new.rs`: foundation_new_xml.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND`, `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CREATE-ONLY`, `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CONTENT`. Status: `PROP-086#SPEC-NEW-COMMAND`, `PROP-086#SPEC-NEW-CREATE-ONLY`, `PROP-086#SPEC-NEW-CONTENT` becomes impl/done in this entry.

**Decisions already made.**
- Use one SpecDoc and one recipe for both formats. No second XML recipe. No changes to the heading grammar. Baseline rows below marked 0 for predecessor-created files; budget new.rs under 350 lines after both entries.
- Baseline file lines (0 = new): crates/vibe-cli/src/commands/spec/new.rs (0), crates/vibe-cli/tests/foundation_spec_new.rs (0). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Replace the temporary Markdown refusal with to_markdown(&doc). Verify from_markdown(&output) == doc before publication. Use the same admission, rollback and JSON paths as XML; refuse extension disagreement independent of direction.
2. Test foundation_new_markdown in UserScratch with explicit --format md and omitted format; compare pivot equality and canonical bytes for title-only and initial kind=design; verify title id=root and section id/title/kind. Create XML twin after MD then MD twin after XML in independent projects; these must refuse target-exists, preserve incumbent bytes, never create requested path. Check resolver address equals expected with numbered slug and no extension.
```text
spec new common/PROP-021-pay.md --title Payments --id PAY --kind design --format md
spec://local.demo/demo/common/PROP-021
```
3. Add a mixed-extension barrier race through the real command (common/PROP-017-a.xml vs common/PROP-017-b.md) to the foundation_new_transaction binary cases in new.rs. Require exactly one created address, one target-exists and no loser document. Require the repaired predecessor’s receipt, post-link-error, foreign-replacement and logical-exclusion tests green together with Markdown parity before promotion. Change only the start-tag status from spec/done to impl/done on `PROP-086#SPEC-NEW-COMMAND`, `PROP-086#SPEC-NEW-CREATE-ONLY`, `PROP-086#SPEC-NEW-CONTENT` in the listed PROP files.

**Not in this entry.** Editing the converter or registering another recipe.

Entries that write `crates/vibe-cli/src/commands/spec/new.rs`, `crates/vibe-cli/tests/foundation_spec_new.rs`, `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml` run one after another.
