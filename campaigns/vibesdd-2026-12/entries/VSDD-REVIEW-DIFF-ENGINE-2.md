# VSDD-REVIEW-DIFF-ENGINE-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The public canonical section renderer returns the exact XML fragment used by the unit digest, without a document wrapper.

**Write.** `crates/vibe-specdoc/src/xml_out.rs`, `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-specdoc/src/xml_out_tests.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-specdoc --lib canonical_review_fragment_is_digest_input`

**Depends on.** `VSDD-FOUNDATION-CHANGE-OP`

**Read first.**
- `crates/vibe-specdoc/src/xml_out.rs`: section_bytes strips initial newline; section and status_attrs
- `crates/vibe-specdoc/src/lib.rs`: to_xml export
- `crates/vibe-specdoc/src/unit_digest.rs`: unit_digest reuses section_bytes
- `crates/vibe-specdoc/src/xml_out_tests.rs`: writer tests

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS`. No promotion here.

**Decisions already made.**
- Expose pub fn section_xml(section:&Section)->String via xml_out and crate reexport; the existing canonical section writer emits valid UTF-8. Refactor its private implementation so both section_bytes and section_xml use identical output (no String::from_utf8_lossy substitutions or second serializer). Preserve existing digest bytes and no trailing newline insertion. Do not iterate label manually; the emitter owns the current representation.
- Baseline file lines: xml_out.rs=490, lib.rs=207, xml_out_tests.rs=151. ≤500 changed lines, src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Add the public function and compiled doctest showing a section retains id/title. Preserve the digest domain prefix and framing; share the existing depth-zero writer, not to_xml with a wrapper subsequently parsed line by line.
2. Add `canonical_review_fragment_is_digest_input` using this literal input or assertion:
```
<A title="A" kind="req" key="before" label="a:b c:d"><relates verb="references" ref="spec://org.fixture/alpha/common/SESSION#B"/><p>one</p><S title="Sub" kind="scenario"/></A>
```
3. Parse input inside spec namespace; assert section_xml().as_bytes()==section_bytes(), no declaration/spec wrapper, both ordered labels, relation, key, body and recursive child survive wrapping and parsing. Repeat with status spec/void and ref pointing to #B; verify heir included. Assert current preexisting digest recipe remains unchanged.

**Not in this entry.** Review row logic and new XML grammar.

Entries that write `crates/vibe-specdoc/src/xml_out.rs`, `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-specdoc/src/xml_out_tests.rs` run one after another.
