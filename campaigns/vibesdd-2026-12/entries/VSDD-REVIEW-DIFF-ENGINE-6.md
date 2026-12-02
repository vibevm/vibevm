# VSDD-REVIEW-DIFF-ENGINE-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Native review lists only unanswered questions from the held current change, in manifest order, with open or stale state.

**Write.** `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/questions.rs`, `crates/vibe-requirements/src/change/review/question_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib review_questions_come_from_held_manifest_in_order`

**Depends on.** `VSDD-REVIEW-REPLAY-3`, `VSDD-REVIEW-DIFF-ENGINE-3`

**Read first.**
- `crates/vibe-cli/src/commands/change/questions.rs`: question_rows, report_question and answer_path
- `crates/vibe-requirements/src/change/capture.rs`: capture_origin and OriginCapture.document_sha256
- `crates/vibe-requirements/src/change/model.rs`: ChangeModel.manifest
- `crates/vibe-requirements/src/change/evaluation.rs`: EvaluationSource and HeldEvaluation
- `crates/vibe-requirements/src/change/documents_cases.rs`: project, change directory and ID

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPEN-QUESTIONS`. Status: `REVIEW-OPEN-QUESTIONS` become impl/done in this entry.

**Decisions already made.**
- Add pub struct OpenQuestion {pub id:String,pub text:String,pub about:Option<String>,pub state:String} in declared order, derive Serialize/Debug/Clone/Eq/PartialEq. pub fn open_questions(selected:&SelectedWorkspace,source:&EvaluationSource)->Result<Vec<OpenQuestion>,QuestionMetadataError>. Define a typed error in questions.rs carrying the question metadata field and parse detail; publicly re-export the function and both types from review/mod.rs. Gate the ordinary library with cargo clippy -p vibe-requirements --lib -- -D warnings. Dialect returns []. Native parses held manifest.metadata()["questions"] using existing asked_at, id, text, about, about_sha256 shape (no metadata -> []). Malformed metadata errors; no questions inferred from prose.
- Baseline file lines: mod.rs=new, questions.rs=new, question_cases.rs=new, PROP-087-change-review-replay-and-coverage.xml=44. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Answered = manifest.documents() contains Refinement with path `refinements/{id}.md`. Filter answered rows; unbound gives open; bound gives open only for matching about_sha256 from capture_origin using current workspace root/self-coordinate, else stale. No lookup of target manifest even on replay. Make the helper callable within review and add dates only to wire-input parser, not output. Origin capture is observation not an op refusal.
2. Add `review_questions_come_from_held_manifest_in_order` using this literal fixture or assertion:
```
[[metadata.questions]]
id="q-2"
text="Retry?"
asked_at="2026-12-02"
[[metadata.questions]]
id="q-1"
text="Source?"
asked_at="2026-12-02"
about="spec://org.fixture/other/common/D#R"
about_sha256="sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
```
3. Use fixture manifest with listed rows and an answered q-3 with declared refinement. Load model once, replace disk manifest with no questions, then call helper on held input. Expect [(q-2,Retry?,null,open),(q-1,Source?,about,stale)] without q-3. Dialect source and missing metadata each yield []. A malformed questions array returns QuestionMetadataError identifying metadata.questions; no empty success, Git diagnostic or model error. No change to plan outcome.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `REVIEW-OPEN-QUESTIONS`.

**Not in this entry.** Writing answers, changing manifest grammar, or interpreting dialect prose.

Entries that write `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/questions.rs`, `crates/vibe-requirements/src/change/review/question_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` run one after another.
