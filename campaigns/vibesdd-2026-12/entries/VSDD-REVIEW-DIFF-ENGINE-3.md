# VSDD-REVIEW-DIFF-ENGINE-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Each operation exposes the correct absent, two-way or three-way line diff without inventing a refused proposal.

**Write.** `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/diff.rs`, `crates/vibe-requirements/src/change/review/diff_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`, `crates/vibe-requirements/src/change/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib diff_matrix_separates_presence_pin_and_outcome`

**Depends on.** `VSDD-REVIEW-DIFF-ENGINE-2`, `VSDD-REVIEW-REPLAY-3`

**Read first.**
- `crates/vibe-requirements/src/change/evaluation.rs`: held selection input
- `crates/vibe-requirements/src/change/fold/report.rs`: OperationOutcome variants, PlannedOperation.current is a String
- `crates/vibe-specdoc/src/xml_out.rs`: section_xml from predecessor

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#DIFF-MODES`, `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS`. Status: `DIFF-MODES` become impl/done in this entry.

**Decisions already made.**
- Declare pub mod review in change/mod.rs (neutral evaluation already exists); re-export diff and DiffFields from review/mod.rs as documented, independently usable library projections, with public result fields and a pure example. Require `cargo clippy -p vibe-requirements --lib -- -D warnings` before any later atom. Provide pub fn diff(before:Option<&str>,after:Option<&str>,pin:Option<&str>,verified:Option<&str>,outcome:OperationOutcome)->DiffFields { diff_mode:&'static str,pinned_base_status:Option<&'static str>,pinned_base_text:Option<String>,unified_diff:Option<String> }. Only a digest admits verified text. Non-digest → null status/base; digest+verified → resolved-git; other digest → unavailable. Missing before wins over resolved base (absent); present+resolved → three-way; other present → two-way.
- Baseline file lines: change/mod.rs=100, review/mod.rs=new, diff.rs=new, diff_cases.rs=new, PROP-087-change-review-replay-and-coverage.xml=44. ≤500 changed lines, src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Generate deterministic valid unified line hunks, no Git process/third-party dependency: drop common prefix/suffix lines, keep up to three lines context on either end of the remaining single hunk, emit removed middle then inserted middle. Correct zero-length ranges and missing-final-newline markers; use `--- current` and `+++ planned`, comparison from `--- base` to `+++ current` for first half. No line changes → empty string, even for pure move; in three-way concatenate nonempty labelled comparisons in specified order. Refused → None even with resolved pin; AlreadyApplied → Some(empty); Apply/Applied → actual comparison, absent start = empty and deleted endpoint = empty, never a fake merge.
2. Add `diff_matrix_separates_presence_pin_and_outcome` using this literal input or assertion:
```
--- current
+++ planned
@@ -1,1 +1,1 @@
-old
+new
```
3. Use `old\n`, `new\n` and `base\n` in tests; table-test 2 presence states × 3 pin statuses × 3 outcomes (Apply, AlreadyApplied, Refused). Assert exact diff and both available and unavailable statuses independent of refusal and absence. Add identical, pure addition/deletion and non-newline endpoints.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `DIFF-MODES`.

**Not in this entry.** Finding Git objects or deriving section text from source formatting.

Entries that write `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/diff.rs`, `crates/vibe-requirements/src/change/review/diff_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`, `crates/vibe-requirements/src/change/mod.rs` run one after another.
