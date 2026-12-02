# VSDD-SPECDOC5-GRAMMAR-5

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Reserved literal body lines survive XML–Markdown round trips at every backslash depth without escaping fenced text.

**Write.** `crates/vibe-specdoc/src/md_attrs.rs`, `crates/vibe-specdoc/src/md_in/metadata.rs`, `crates/vibe-specdoc/src/md_in.rs`, `crates/vibe-specdoc/src/md_in/map.rs`, `crates/vibe-specdoc/src/md_out.rs`, `crates/vibe-specdoc/src/md_out/positions.rs`, `crates/vibe-specdoc/src/md_in_tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-specdoc --lib specdoc5_reserved_prefixes`

**Depends on.** `VSDD-SPECDOC5-GRAMMAR-4`

**Read first.**
- `crates/vibe-specdoc/src/md_attrs.rs`: status and relation recognizers.
- `crates/vibe-specdoc/src/md_in/metadata.rs`: normalized scan sidecar.
- `crates/vibe-specdoc/src/md_in.rs`: Adapter::unit_from_fact and fence_block.
- `crates/vibe-specdoc/src/md_in/map.rs`: TextSource.bytes, record_fact.
- `crates/vibe-specdoc/src/md_out.rs`: block_md, emit_unit_body, fenced_md, render.
- `crates/vibe-specdoc/src/md_out/positions.rs`: Output::record_text, append_quoted, remap.
- `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml`: STATUS-RELATES-PLACEMENT and BYTE-STABLE-LAW.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-090#STATUS-RELATES-PLACEMENT`, `spec://org.vibevm.core/vibevm/common/PROP-090#PROJECTION-CARRIES-MODEL`, `spec://org.vibevm.core/vibevm/common/PROP-078#PROJECTION-READ-KEEPS-WORKING`. Status: only STATUS-RELATES-PLACEMENT becomes impl/done here. Leave both projection-equality facts spec/done until CONVERSION-1 verifies the representable subset and the real native refusal.

**Decisions already made.**
- Apply escaping to physical output lines, not each list cell or quoted logical unit. Only the reserved literal prefixes at column zero outside code fences change. Metadata lines produced by the writer are not body. Preserve text offsets relative to the original bytes and never reinterpret decoded lines as syntax.
- Budget ~300 changed lines. Baseline wc -l, in Write order: new, new, 592, 109, 526, 177, 147, 66. Keep Rust src files below 600 lines; scope new modules with specmark::scope!, mark public functions with #[spec(implements = fact URI)], add compiled doctests on public lib.rs items and public traits. No production unwrap/expect in gated crates. cargo fmt; clippy -D warnings; specmap.json regeneration is lead-only.

**Tests and steps.**
1. In md_attrs implement `pub(crate) fn escape_prefix(line: &str) -> bool` and `pub(crate) fn literal_prefix(line: &str) -> bool`: emit an extra backslash before `#`, `@status:`, `@relates:`, or a nonempty backslash run immediately before `#` or `@`. On read remove exactly one for any positive run before `#`, a single backslash before either reserved keyword, or at least two backslashes before `@`. A lone backslash before @other is not a syntax escape. Match complete byte prefixes, never trim.
2. In metadata preparation record escaped body lines by physical line number, mask the literal `#` or `@` from progress-core lexical detection at the same byte offset (e.g. ASCII x), never reclassify the unescaped bytes as markers. Restore the original literal marker and remove exactly the one slash at scalar extraction and mapped byte capture. Keep surrounding same-paragraph lines together; never escape/decode or mask code blocks. Use existing block classification, including wide and tilde fences; preserve CRLF boundaries and UTF-8 byte mapping.
3. In the writer render each block into Output first, then insert escape prefixes at the final physical body-line boundaries with Output::remap for TextSite/HeadingSite/Bounds. Exclude actual fenced regions and metadata/fact syntax, not merely lines with a backtick. Do not separately escape quote/list/table cells when their physical marker already protects the start.
4. Add `specdoc5_reserved_prefixes` in md_in_tests. Use this literal XML; assert from_markdown(to_markdown(doc)) == doc, same XML canonical bytes, unit_digest and same Markdown bytes after second emission. Verify every outside line gained exactly one slash, no change inside fence, child literal stayed a paragraph, no relation/status invented. Test both projection loaders with D.xml and compare their Markdown to the direct emitter.
```xml
<spec xmlns="https://vibevm.org/spec/1"><R title="R" kind="req"><p>@status:spec/done
@relates:serves spec://org.demo/p/D#R
\@literal
\\@literal
\\\@status:spec/work</p><fence lang="text">@status:spec/done
\@literal</fence><C title="C"><p>@relates:literal</p></C></R></spec>
```
Independently parse native XML `<spec xmlns="https://vibevm.org/spec/1"><R title="R"><p>## Fake {#Fake}</p></R></spec>`. Assert the emitted body line is `\## Fake {#Fake}`, and each loader and direct writer reparses to exactly R with one ordinary paragraph, no child or Fake unit and unchanged R digest. Include `#`, `#not-a-heading`, one and two literal backslashes before `#`, multiline paragraphs, and `## Fake {#Fake}` inside a fence; check exact bytes (one added slash outside, none inside) and mapped offsets at the marker.
Exercise leading/trailing blank lines and malformed unescaped relation after body separately; compare byte maps with the source at the @ and following byte on both sides.
5. Align PROP-090#STATUS-RELATES-PLACEMENT with the approved `#` and backslash-run rule and promote only this fact to impl/done. CONVERSION-1 owns the two projection promotions; this prefix fixture alone is not proof of universal reversibility.

**Not in this entry.** Documentation-only blocks whose Markdown projection is intentionally one-way.

Entries that write `crates/vibe-specdoc/src/md_attrs.rs`, `crates/vibe-specdoc/src/md_in/metadata.rs`, `crates/vibe-specdoc/src/md_in.rs`, `crates/vibe-specdoc/src/md_in/map.rs`, `crates/vibe-specdoc/src/md_out.rs`, `crates/vibe-specdoc/src/md_out/positions.rs`, `crates/vibe-specdoc/src/md_in_tests.rs`, `vibevm/vibespecs/common/PROP-090-specdoc5-reversible-markdown.xml` run one after another.
