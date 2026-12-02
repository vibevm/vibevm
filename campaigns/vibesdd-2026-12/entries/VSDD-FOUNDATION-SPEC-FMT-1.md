# VSDD-FOUNDATION-SPEC-FMT-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** XML preflight reports every dropped XML comment at its physical opening line, including duplicate occurrences.

**Write.** `crates/vibe-specdoc/src/xml_annotations.rs`, `crates/vibe-specdoc/src/xml_annotations/format_loss.rs`, `crates/vibe-specdoc/src/lib.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-specdoc --lib foundation_fmt_comment_occurrences`

**Depends on.** none

**Read first.**
- `crates/vibe-specdoc/src/xml_annotations/comments.rs`: XmlCommentSpan.start and xml_comment_spans.
- `crates/vibe-specdoc/src/xml_annotations.rs`: observe_annotated_xml returns only canonical c1 semantic events.
- `crates/vibe-specdoc/src/lib.rs`: public reexports.
- `crates/vibe-specdoc/src/xml_out.rs`: to_xml.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS`. No status change.

**Decisions already made.**
- Export pub fn xml_format_observation(input: &str) -> crate::Result<(String, Vec<usize>)>. Keep observation and emission on the same retained input. Public module xml_annotations is private at the crate root; re-export the function as vibe_specdoc::xml_format_observation. Output contains no XML comments: all actual tokens, not just generated c1 comments, are dropped. No substring matching or deduplication.
- Baseline file lines (0 = new): crates/vibe-specdoc/src/xml_annotations.rs (334), crates/vibe-specdoc/src/xml_annotations/format_loss.rs (0), crates/vibe-specdoc/src/lib.rs (207). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Use observe_annotated_xml(input) for model and semantic events; emit to_xml(&doc) and observe its semantic events for loss classification. For all actual input comments discarded by this writer, call xml_comment_spans(input) and map each span.start to its 1-based physical line, counting bare CR, bare LF and CRLF as one break each. Scan bytes once with monotonically advancing cursor; preserve source order and duplicate line numbers. Convert XmlCommentScanError.offset (UTF-8 byte position) through the same physical-line counter before calling Error::at(line, message); scan for lexical errors before semantic parsing can mask that location. Do not zip semantic entries with all tokens; ordinary comments have no semantic entry. Exclude escaped markup and CDATA text from comment locations.
2. Add foundation_fmt_comment_occurrences using the literal XML; expect [2,3,3,4], no real comment in canonical output, c1 annotation gone, text still contains literal angle brackets after reparse. Add a malformed multiline source with a multibyte prefix and assert error.line, plus duplicate comments after bare CR and after CRLF; assert both duplicates share the expected physical line.
```text
<spec xmlns="https://vibevm.org/spec/1">
<!--same-->
<!--same--><!--same-->
<!-- vibe:c1 embed: x -->
<p>&lt;!--same--&gt;</p>
</spec>
```

**Not in this entry.** CLI reporting, mutating files or changing XML rendering.

Entries that write `crates/vibe-specdoc/src/xml_annotations.rs`, `crates/vibe-specdoc/src/xml_annotations/format_loss.rs`, `crates/vibe-specdoc/src/lib.rs` run one after another.
