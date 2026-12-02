# VSDD-REVIEW-DIFF-ENGINE-9

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Review JSON projects one completed fold, including canonical operation text, structural destinations and optional coverage from that evaluation.

**Write.** `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/report.rs`, `crates/vibe-requirements/src/change/review/report_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib review_report_projects_one_fold_and_joins_its_exact_sets`

**Depends on.** `VSDD-REVIEW-DIFF-ENGINE-7`, `VSDD-REVIEW-DIFF-ENGINE-1`, `VSDD-REVIEW-DIFF-ENGINE-3`, `VSDD-REVIEW-DIFF-ENGINE-5`, `VSDD-REVIEW-DIFF-ENGINE-6`, `VSDD-REVIEW-COVERAGE-S4-5`

**Read first.**
- `crates/vibe-requirements/src/change/evaluation.rs`: evaluate and HeldEvaluation
- `crates/vibe-requirements/src/change/review/questions.rs`: open_questions
- `crates/vibe-requirements/src/change/review/git_base.rs`: GitBases
- `crates/vibe-requirements/src/change/review/diff.rs`: DiffFields
- `crates/vibe-requirements/src/change/fold/report.rs`: FoldPlan, WouldDrop and PlannedOperation
- `crates/vibe-requirements/src/change/model/documents.rs`: parent_of, find_section
- `crates/vibe-requirements/src/coverage/query.rs`: coverage_for_evaluation
- `crates/vibe-specdoc/src/xml_out.rs`: canonical section emitter

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS`, `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-POWERED-BY-FOLD`, `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-IS-NOT-A-VERDICT`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-IS-NOT-A-VERDICT`. Status: `REVIEW-OPERATION-MEMBERS` become impl/done in this entry.

**Decisions already made.**
- Public change::review::review_change(selected:&SelectedWorkspace,id:&str,against:Option<&str>,with_coverage:bool,today:&str,provider:&dyn TraceCoverageProvider)->Result<ChangeReviewReport,ReviewError>. ReviewError transparent wrappers for ReplayError, QuestionMetadataError and CoverageError. Evaluate once then project; construct GitBases once for entire report and only on digest pins. Never call coverage_query with the change id to replan. No derived verdict and no extra JSON wrapper.
- Baseline file lines: mod.rs=new, report.rs=new, report_cases.rs=new, PROP-087-change-review-replay-and-coverage.xml=44. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Define Serialize structs in exact order. ChangeReviewReport: protocol (vibe-change-review/1), change (unqualified String), target_ref, target_oid, aggregate_freshness:Freshness, writable_preview:WritablePreview, operations:Vec<ReviewOperation>, affected_addresses, new_addresses, would_drop:Vec<WouldDrop>, open_questions, coverage:Option<Vec<CoverageRow>>, coverage_snapshot:Option<CoverageSnapshot>, diagnostics:Vec<Diagnostic>. ReviewOperation members id,class,target,parent,old_parent,rename_target,freshness,outcome,code,base_pin,current_digest,planned_digest,diff_mode,pinned_base_status,before_text,after_text,pinned_base_text,unified_diff. Use String for owned text, Option<String> for nullable text/digests; keep Freshness/OperationOutcome types. Use the per-operation view anchored at its evaluated target including void, after by resulting target (rename uses destination), current/after digests from the sections shown not fold sentinel `absent`. Use baseline evaluated section on both sides for already-applied (use live renamed result when applicable), None on both when absent. On refusal after/planned null. Read immutable ordered views from ENGINE-7; never consult the final document to reconstruct another operation. Use declared destinations verbatim. Use exact canonical fragment for every text, retain void status/heir. Pass independently verified base through diff matrix. For optional coverage call coverage_for_evaluation with selected root, change id, held affected/new slices, target and producer witness; take its rows and snapshot; no evidence or map build when not requested.
2. Add `review_report_projects_one_fold_and_joins_its_exact_sets` using this literal fixture or assertion:
```
["protocol","change","target_ref","target_oid","aggregate_freshness","writable_preview","operations","affected_addresses","new_addresses","would_drop","open_questions","coverage","coverage_snapshot","diagnostics"]
```
3. Check serde_json::to_string key order with a streaming visitor or literal offsets (not Value object order). Compare operation rows to same held evaluation including would_drop and diagnostics; assert whole-report members above, all operation keys including explicit nulls. Cover add, move with same text old/destination parent, rename destination, tombstone remove and already-applied, missing refused target. With coverage=true count one provider invocation, including replay==HEAD suppressed; false → both coverage fields null. Assert the nested missing-document replay returns absent + resolved-git with the correct canonical pinned text from HEAD, and malformed metadata returns the typed question refusal with no report. No stdout and no mutation.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `REVIEW-OPERATION-MEMBERS`.

**Not in this entry.** Text/PR formatting and transport invocation.

Entries that write `crates/vibe-requirements/src/change/review/mod.rs`, `crates/vibe-requirements/src/change/review/report.rs`, `crates/vibe-requirements/src/change/review/report_cases.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` run one after another.
