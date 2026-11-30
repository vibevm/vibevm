# POLY-OVERLAY-APPLY-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::apply_fold` writes the planned native documents in path order only when every check passed, refuses a document that is not byte-stable (`fold-would-reformat`), a Markdown result with model attributes (`unsupported-target-format`) and a file that changed since it was read (`stale-base`), reads every written file back, and restores all of them on a digest mismatch (`post-verify-mismatch`), returning a `vibe-fold-result/1` document.

**Write.** `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/fold/apply.rs`, `crates/vibe-requirements/src/change/fold_apply_cases.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/lib.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::fold_apply_cases`

**Depends on.** POLY-OVERLAY-PLAN-4, POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-requirements/src/change/fold/plan.rs` and `fold/report.rs` (from POLY-OVERLAY-PLAN-1..4: `FoldEvaluation { plan, documents, touched }`, `TouchedUnit`, `FoldPlan::refused`, `PlannedOperation`, `OperationOutcome`; the private `wording`, which this entry does not call)
- `crates/vibe-requirements/src/change/model/documents.rs` (from POLY-OVERLAY-MODEL-2: `CurrentDocument { document, path, form, bytes, doc }`, `DocumentForm`, `find_section`)
- `crates/vibe-specdoc/src/lib.rs` (`from_xml`, `to_xml`, `from_markdown`, `to_markdown`; `has_model_attributes(doc: &SpecDoc) -> bool` exists once capability POLY-MODEL-ATTRS is done)
- `crates/vibe-safefs/src/file/project_methods.rs` (`Project::write_atomic(&self, relative: &str, bytes: &[u8]) -> Result<Published, PublishError>`; the read is `Project::read_source_bytes(&self, relative: &str) -> Result<Option<Vec<u8>>>` of `source_read.rs` beside it)
- `crates/vibe-requirements/src/change/fold_effect_cases.rs` (the `evaluate` helper; the fixtures it imports from `documents_cases.rs` are `project(delta: &str, payloads: &[(&str, &str)], session: &str) -> tempfile::TempDir`, `load(root: &tempfile::TempDir) -> (ChangeModel, DocumentSet)`, `SESSION` and `ADDR`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (facts FOLD-NOTHING-WRITTEN-BEFORE-CHECKS, FOLD-INPUT-DRIFT, FOLD-WRITE-NATIVE, FOLD-WRITE-ORDER, FOLD-POST-VERIFY, FOLD-RESULT-REPORT, FOLD-OUTCOME-WORDS; the result JSON example of section 6)
- `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` (fact MARKDOWN-FORM-UNSUPPORTED)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE, #FOLD-INPUT-DRIFT, #FOLD-NOTHING-WRITTEN-BEFORE-CHECKS, #FOLD-WRITE-ORDER, #FOLD-POST-VERIFY, #FOLD-RESULT-REPORT, #FOLD-OUTCOME-WORDS (all under spec://org.vibevm.core/vibevm/common/PROP-080). Status: all seven become impl/done in this entry. FOLD-STEPS stays spec/done (its step 7 also names FOLD-WRITE-DIALECT, which POLY-WRITEBACK builds).

**Decisions already made.**
- Byte-stability is tested in the document's own form, exactly as PROP-080 FOLD-WRITE-NATIVE states it (its text already says so; no entry edits it): an XML document is byte-stable when `vibe_specdoc::to_xml` of what `vibe_specdoc::from_xml` reads from its bytes gives exactly those bytes, a Markdown document when `vibe_specdoc::to_markdown` of what `vibe_specdoc::from_markdown` reads gives exactly those bytes. It is never a conversion to the other form (`vibe_specdoc::convert`): a document with kinds cannot be converted to Markdown (PROP-078 MARKDOWN-FORM-UNSUPPORTED) and must still be foldable, which test 3 shows on the kinded `SESSION`.
- Diagnostics are `vibe_dialect::Diagnostic` values; `apply.rs` imports exactly `use vibe_dialect::{Diagnostic, Severity};` and `use vibe_dialect::diagnostic::{FOLD_WOULD_REFORMAT, POST_VERIFY_MISMATCH, STALE_BASE, UNSUPPORTED_TARGET_FORMAT};`. No code is written as a string literal in production code.
- `apply.rs` words its own refusals with a private `fn wording(code: &str) -> (&'static str, &'static str)` giving (message, fix); the `wording` of `fold/plan.rs` is private and that file is not in this entry's write area. `fold-would-reformat` — `the document is not byte-stable in its own form` / `rewrite the document in its canonical form first`; `unsupported-target-format` — `the document form cannot carry the result` / `convert the document to XML first`; `stale-base` (input drift) — `the file changed after the fold read it` / `run vibe change apply again`. Each new refusal of steps 2 and 3 gives one `Diagnostic { severity: Severity::Error, code, message, file: Some(<path of the file>), start_line: None, end_line: None, address: Some(<target of the operation>), fix: Some(fix) }` per refused operation, in fold order.
- New child module `fold/apply.rs` (declared `mod apply;` in `fold/mod.rs`, re-exported with `pub use apply::{FOLD_RESULT_PROTOCOL, FoldOutcome, FoldResult, ResultOperation, apply_fold};` there and in `change/mod.rs`). Line 2: `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE");`. Items:
  - `pub const FOLD_RESULT_PROTOCOL: &str = "vibe-fold-result/1";`
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "lowercase")] pub enum FoldOutcome { Applied, Refused, Restored }`.
  - `#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] pub struct ResultOperation { pub id: String, pub outcome: OperationOutcome, pub code: Option<&'static str>, pub result: Option<String> }`.
  - `#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] pub struct FoldResult { pub protocol: &'static str, pub change: String, pub outcome: FoldOutcome, pub operations: Vec<ResultOperation>, pub files: Vec<String>, pub diagnostics: Vec<vibe_dialect::Diagnostic> }`.
  - `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE")] pub fn apply_fold(selected: &vibe_workspace::SelectedWorkspace, model: &ChangeModel, docs: &DocumentSet, evaluation: FoldEvaluation) -> Result<FoldResult, ModelError>` (`ModelError::Unavailable("selected node".into())` when the project cannot be opened; every refusal is a `FoldResult`, not an error).
- `apply_fold`, in order (nothing is written before step 5):
  1. `evaluation.plan.refused()`: outcome `Refused`, operations copied from the plan rows (`outcome`, `code`, `result: None`), `files` empty, diagnostics = the plan's.
  2. For each document of `evaluation.documents` (ascending by `CurrentDocument::path`), with its `CurrentDocument` from `docs`: not byte-stable → every `Apply` operation whose target is in it is refused with `FOLD_WOULD_REFORMAT`; a `Markdown` document whose result has `vibe_specdoc::has_model_attributes` → `UNSUPPORTED_TARGET_FORMAT`; otherwise the output bytes are `to_xml(result)` or `to_markdown(result)`. Any refusal: outcome `Refused`, nothing written.
  3. Input drift: read each file to be written once more with `read_source_bytes(&doc.path)`; bytes that differ from `CurrentDocument::bytes` (or a failed or empty read) refuse every `Apply` operation on that file with `STALE_BASE`; outcome `Refused`, nothing written.
  4. Keep the original bytes of every file to write.
  5. Write the files one after another in ascending byte order of `path` with `write_atomic`. A failed write restores every file already written from the kept bytes and gives outcome `Restored`.
  6. Read every written file again, parse it in its form, and compare `unit_digest` of every `TouchedUnit` of that document (found by id at any depth) with its digest; a difference, a parse failure or a missing unit restores every written file from the kept bytes, gives outcome `Restored` and adds one diagnostic with `severity: Severity::Error`, code `POST_VERIFY_MISMATCH`, `address` = `spec://<model.manifest.coordinate()>/<document>#<id>` of the first differing unit, `file` = its path, no lines, message `a unit read back after writing does not have the planned digest`, fix `report this as a defect; the files were restored`. All equal: outcome `Applied`, `files` = the written paths in ascending order.
- Operation rows of the result, in fold order: `Apply` rows become `Applied` with `result` = the row's `planned` when the outcome is `Applied`; they stay `Apply` with `result: None` when the outcome is `Refused` or `Restored`; refused rows keep `Refused` and their code (the earliest refusal wins); `AlreadyApplied` rows keep it with `result: None`. Diagnostics: the plan's, then the new ones of this entry (the per-operation refusals of steps 2 and 3, or the one `post-verify-mismatch` of step 6), worded as decided above.
- Two doc edits (planner decision: with this entry the crate stops being read-only). Nothing else of either doc changes, and the crate doctest stays as it is. In `crates/vibe-requirements/src/lib.rs` (96 lines at the planning commit) replace the first line
```
//! # vibe-requirements — the R7.5 read-only requirements query library
```
  with
```
//! # vibe-requirements — the R7.5 requirements query library and the change fold
```
  replace the line
```
//! The library is read-only and credential-free by construction: it
```
  with
```
//! The query is read-only and credential-free by construction: it
```
  and insert directly after the line `//! the lifecycle engine.` these six lines:
```
//!
//! Two parts of the `change` module write project files, and only under
//! the fold rules of PROP-080: `change::fold` (`vibe change apply`) writes
//! the target documents of a change after every check passed, and
//! `change::close` (`vibe change close`) writes the change's `closure.toml`.
//! Everything else in this crate only reads.
```
  In `crates/vibe-requirements/src/change/mod.rs` replace the first line
```
//! Read-only authored change observation; no scheduler or mutation authority.
```
  with these two lines (the `specmark::scope!` line follows them unchanged):
```
//! Authored changes: read-only observation and planning, except that `fold` and
//! `close` write project files under the fold rules of PROP-080; no scheduler.
```
  (`change::close` arrives with POLY-OVERLAY-CLOSE-2; the doc names it now so that it is written once.)
- No `unwrap`/`expect` in production code. `apply.rs` and the test file stay under 600 lines. clippy `-D warnings`.

**Tests and steps.**
1. Create `apply.rs` with its own `wording`, add the re-exports, and make the two doc edits.
2. Create `fold_apply_cases.rs` (declared `#[cfg(test)] mod fold_apply_cases;` in `change/mod.rs`) with `use super::*;`, `use super::documents_cases::{ADDR, SESSION, load, project};`, `use super::freshness_cases::REPLACE_15;`, and a delta constant `REPLACE` = `"schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT\"\npayload = \"payload/op-1.xml\"\n"` (payload `("op-1.xml", REPLACE_15)`; every plan uses `allow_unpinned = true`). Helper `fn session(root: &tempfile::TempDir) -> String` reads `<root>/vibevm/vibespecs/common/SESSION.xml`.
3. Test `apply_writes_the_planned_document_and_verifies_it` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-POST-VERIFY")]`: `project(REPLACE, &[("op-1.xml", REPLACE_15)], SESSION)`, `load`, `plan_fold`, `apply_fold`: `outcome == FoldOutcome::Applied`, `files == ["vibevm/vibespecs/common/SESSION.xml"]`, `operations[0].outcome == OperationOutcome::Applied` with `result` equal to the plan row's `planned`, and `session(&root) == SESSION.replace("30 minutes", "15 minutes")`; `serde_json::to_value(&result)` has `protocol == "vibe-fold-result/1"` and `outcome == "applied"`.
4. Test `a_document_that_is_not_byte_stable_is_refused` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE")]`: session text `SESSION.replace("  <title>Session</title>\n", "  <title>Session</title>\n\n")` (an extra blank line the writer would drop). Result `Refused`, the row `(Refused, Some("fold-would-reformat"))`, `files` empty, the file still holds the session text byte for byte. A second fixture: `project` with `SESSION` and a delta of one operation, op-1 `replace` of `spec://org.fixture/alpha/common/LOGIN#LOCKOUT` with `payload = "payload/op-1.xml"`, the payload `op-1.xml` = `"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <LOCKOUT title=\"Lockout\" kind=\"req\" key=\"Lockout\">\n    <p>The system SHALL lock an account after 3 failures.</p>\n  </LOCKOUT>\n</spec>\n"`, and, written by the test before `load`, the file `<specs root>/common/LOGIN.md` = `vibe_specdoc::to_markdown(&vibe_specdoc::from_markdown("# Login\n\n## Lockout {#LOCKOUT}\n\nThe system SHALL lock an account after 5 failures.\n").unwrap())` (canonical by construction): the row is refused with `unsupported-target-format` and `LOGIN.md` is unchanged.
5. Test `drift_and_post_verify_mismatch_leave_the_files_as_they_were` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-INPUT-DRIFT")]`: plan on the `REPLACE` fixture, then write `SESSION.replace("5 minutes", "6 minutes")` into the file, then `apply_fold`: `Refused`, row code `stale-base`, the file holds the `6 minutes` text. On a fresh fixture, plan, set `evaluation.touched[0].digest = format!("sha256:{}", "0".repeat(64))`, `apply_fold`: outcome `FoldOutcome::Restored`, a diagnostic with code `post-verify-mismatch` and `address == Some(format!("{ADDR}#IDLE-TIMEOUT"))`, `files` empty, the row outcome `Apply` with `result == None`, and `session(&root) == SESSION`.
6. In `PROP-080-overlay-operations-and-fold.xml` change no text; only replace `<FOLD-WRITE-NATIVE fact="true" status="spec/done">`, `<FOLD-INPUT-DRIFT fact="true" status="spec/done">`, `<FOLD-NOTHING-WRITTEN-BEFORE-CHECKS fact="true" status="spec/done">`, `<FOLD-WRITE-ORDER fact="true" status="spec/done">`, `<FOLD-POST-VERIFY fact="true" status="spec/done">`, `<FOLD-RESULT-REPORT fact="true" status="spec/done">` and `<FOLD-OUTCOME-WORDS fact="true" status="spec/done">` with the same text ending in `status="impl/done">`. Run the check, `cargo test -p vibe-requirements --lib change::fold_`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** The CLI (POLY-OVERLAY-APPLY-2), dialect files and patch backends (POLY-WRITEBACK), the closure (POLY-OVERLAY-CLOSE), and writing documents outside the target documents.

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/lib.rs` (POLY-MODEL-UNITS-3 and POLY-PROCESS-STATUS-1 also write it), `fold/mod.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
