# POLY-WRITEBACK-APPLY-10

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The write half of every fold is one set of crate helpers in `crates/vibe-requirements/src/change/fold/write.rs` (the result as the plan leaves it, the drift check, the ordered write with its restore, the comparison after writing, the rows of an applied fold), which `apply_fold` calls with every native result unchanged and which also handle a file that the fold creates: it counts as changed when it appeared after the read, and the restore removes it.

**Write.** `crates/vibe-requirements/src/change/fold/write.rs` (new), `crates/vibe-requirements/src/change/fold/write_cases.rs` (new), `crates/vibe-requirements/src/change/fold/apply.rs`, `crates/vibe-requirements/src/change/fold/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::fold::write_cases`

**Depends on.** POLY-OVERLAY-APPLY

**Read first.**
- `crates/vibe-requirements/src/change/fold/apply.rs` (POLY-OVERLAY-APPLY-1): `apply_fold` and its six steps, its private `wording`, `FOLD_RESULT_PROTOCOL`, `FoldOutcome`, `FoldResult`, `ResultOperation`.
- `crates/vibe-requirements/src/change/fold/plan.rs` and `fold/report.rs` (POLY-OVERLAY-PLAN): `TouchedUnit { document, id, digest }`, `FoldPlan { protocol, change, freshness, operations, would_drop, diagnostics }`, `PlannedOperation { id, class, target, parent, freshness, outcome, code, base, current, planned, renamed_to }`, `OperationOutcome`, `FOLD_PLAN_PROTOCOL`.
- `crates/vibe-requirements/src/change/model.rs` and `model/documents.rs` (POLY-OVERLAY-MODEL-2): the crate-private `find_section` and `split_address`; `CurrentDocument { document, path, form, bytes, doc }`.
- `crates/vibe-requirements/src/change/fold_apply_cases.rs` (POLY-OVERLAY-APPLY-1) and `crates/vibe-cli/tests/cli_change_apply.rs` (POLY-OVERLAY-APPLY-2): the guard of this entry; they must pass unchanged.
- `crates/vibe-safefs/src/file/project_methods.rs` and `source_read.rs`: `Project::open(root)`, `write_atomic(relative, bytes)` (creates missing parents), `remove_file(relative)`, `read_source_bytes(relative) -> Result<Option<Vec<u8>>>`.
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`: FOLD-INPUT-DRIFT, FOLD-WRITE-ORDER, FOLD-POST-VERIFY, FOLD-RESULT-REPORT.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-INPUT-DRIFT`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-ORDER`, `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-POST-VERIFY` and `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-RESULT-REPORT` (impl/done since POLY-OVERLAY-APPLY-1; this entry moves their code into one place shared by both folds). No status changes in this entry.

**Decisions already made.**
- Planner decision of 2026-11-30: one fold, no repeated write logic. The parts of `apply_fold` that the dialect fold (POLY-WRITEBACK-APPLY-5) also needs move into `write.rs`; both folds call them and no second copy exists. Byte-stability, the Markdown refusal and the parse of a written native file stay in `apply.rs`; the closure, the archive move and the read after writing of a dialect fold stay in `dialect_apply.rs`.
- The check before and after the work: no test module `fold::write_cases` exists today, so the filter matches nothing and the wrapper exits 1. After the work three tests run and pass.
- New file `crates/vibe-requirements/src/change/fold/write.rs`, declared `mod write;` in `fold/mod.rs` with `#[cfg(test)]` and `mod write_cases;` beside it (no re-export: both callers are modules of `fold`), exactly:
  ```rust
  //! The write half of every fold, native or dialect (PROP-080 FOLD-INPUT-DRIFT,
  //! FOLD-WRITE-ORDER, FOLD-POST-VERIFY, FOLD-RESULT-REPORT): the result as the
  //! plan leaves it, the drift check, the ordered write and its restore, the
  //! comparison after writing and the rows of an applied fold. `apply_fold` and
  //! `apply_dialect_fold` call these functions; no second copy of them exists.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-ORDER");

  use vibe_dialect::diagnostic::{POST_VERIFY_MISMATCH, STALE_BASE};
  use vibe_dialect::{Diagnostic, Severity};
  use vibe_safefs::Project;
  use vibe_specdoc::doc::SpecDoc;

  use super::apply::{FOLD_RESULT_PROTOCOL, FoldOutcome, FoldResult, ResultOperation};
  use super::plan::TouchedUnit;
  use super::report::{FoldPlan, OperationOutcome};
  use crate::change::model::{find_section, split_address};

  /// One file a fold writes: the document it holds (the key of the document
  /// set, such as `common/SESSION` or `openspec/session`), its path relative to
  /// the node root, the bytes step 1 read (`None` for a file the fold creates)
  /// and its new bytes.
  pub(crate) struct FileWrite {
      pub(crate) document: String,
      pub(crate) path: String,
      pub(crate) old: Option<Vec<u8>>,
      pub(crate) new: Vec<u8>,
  }

  /// The result as the plan leaves it: one row per plan row with its outcome
  /// and code and no result, no file, the plan's diagnostics, and the outcome
  /// `refused` (PROP-080 FOLD-RESULT-REPORT).
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-RESULT-REPORT")]
  pub(crate) fn result_from_plan(plan: &FoldPlan) -> FoldResult {
      FoldResult {
          protocol: FOLD_RESULT_PROTOCOL,
          change: plan.change.clone(),
          outcome: FoldOutcome::Refused,
          operations: plan
              .operations
              .iter()
              .map(|row| ResultOperation {
                  id: row.id.clone(),
                  outcome: row.outcome,
                  code: row.code,
                  result: None,
              })
              .collect(),
          files: Vec::new(),
          diagnostics: plan.diagnostics.clone(),
      }
  }

  /// PROP-080 FOLD-INPUT-DRIFT, directly before the first write: each file is
  /// read once more. A file whose read does not give exactly `old` (a failed
  /// read counts as a change, and so does a file that appeared where the fold
  /// creates one) has drifted. Every row of `result` that is still `apply` and
  /// whose target lies in a drifted document is refused with `stale-base`, in
  /// fold order, each with one Error diagnostic. True when nothing drifted.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-INPUT-DRIFT")]
  pub(crate) fn check_drift(
      project: &Project,
      files: &[FileWrite],
      plan: &FoldPlan,
      result: &mut FoldResult,
  ) -> bool {
      let drifted: Vec<&FileWrite> = files
          .iter()
          .filter(|file| project.read_source_bytes(&file.path).ok() != Some(file.old.clone()))
          .collect();
      for (row, out) in plan.operations.iter().zip(result.operations.iter_mut()) {
          let Some(file) = split_address(&row.target)
              .and_then(|(document, _)| drifted.iter().find(|file| file.document == document))
          else {
              continue;
          };
          if out.outcome != OperationOutcome::Apply {
              continue;
          }
          out.outcome = OperationOutcome::Refused;
          out.code = Some(STALE_BASE);
          result.diagnostics.push(Diagnostic {
              severity: Severity::Error,
              code: STALE_BASE,
              message: "the file changed after the fold read it".to_string(),
              file: Some(file.path.clone()),
              start_line: None,
              end_line: None,
              address: Some(row.target.clone()),
              fix: Some("run vibe change apply again".to_string()),
          });
      }
      drifted.is_empty()
  }

  /// PROP-080 FOLD-WRITE-ORDER: write the files one after another, in the
  /// order given (callers sort them by path). When a write fails, every file
  /// already written is put back and the answer is false.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-ORDER")]
  pub(crate) fn write_in_order(project: &Project, files: &[FileWrite]) -> bool {
      for (written, file) in files.iter().enumerate() {
          if project.write_atomic(&file.path, &file.new).is_err() {
              restore(project, files.get(..written).unwrap_or_default());
              return false;
          }
      }
      true
  }

  /// Put every file back: its old bytes, or no file when the fold created it.
  /// An error here is ignored: nothing is left to undo it with.
  pub(crate) fn restore(project: &Project, files: &[FileWrite]) {
      for file in files {
          let _ = match &file.old {
              Some(old) => project.write_atomic(&file.path, old).map(|_| ()).map_err(|_| ()),
              None => project.remove_file(&file.path).map(|_| ()).map_err(|_| ()),
          };
      }
  }

  /// PROP-080 FOLD-POST-VERIFY: the first of `units` whose section in the
  /// document read back after writing is missing or has another unit digest.
  /// `read_back` gives the document read back for a document key, or `None`
  /// when it could not be read or parsed.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-POST-VERIFY")]
  pub(crate) fn first_mismatch<'a, 'b>(
      units: impl IntoIterator<Item = &'a TouchedUnit>,
      read_back: impl Fn(&str) -> Option<&'b SpecDoc>,
  ) -> Option<&'a TouchedUnit> {
      units.into_iter().find(|unit| {
          read_back(&unit.document)
              .and_then(|doc| find_section(&doc.sections, &unit.id))
              .is_none_or(|section| vibe_specdoc::unit_digest(section) != unit.digest)
      })
  }

  /// The `post-verify-mismatch` diagnostic of PROP-080 FOLD-POST-VERIFY for
  /// `unit`, or for no unit when nothing could be read back; its `file` is the
  /// path of the written file that holds the unit's document.
  pub(crate) fn mismatch(coordinate: &str, unit: Option<&TouchedUnit>, files: &[FileWrite]) -> Diagnostic {
      Diagnostic {
          severity: Severity::Error,
          code: POST_VERIFY_MISMATCH,
          message: "a unit read back after writing does not have the planned digest".to_string(),
          file: unit
              .and_then(|unit| files.iter().find(|file| file.document == unit.document))
              .map(|file| file.path.clone()),
          start_line: None,
          end_line: None,
          address: unit.map(|unit| format!("spec://{coordinate}/{}#{}", unit.document, unit.id)),
          fix: Some("report this as a defect; the files were restored".to_string()),
      }
  }

  /// An applied fold (PROP-080 FOLD-RESULT-REPORT): every row that is still
  /// `apply` becomes `applied` with its planned digest as `result`, `files` is
  /// `written` in ascending byte order, and the outcome is `applied`.
  pub(crate) fn finish_applied(result: &mut FoldResult, plan: &FoldPlan, mut written: Vec<String>) {
      for (row, out) in plan.operations.iter().zip(result.operations.iter_mut()) {
          if out.outcome == OperationOutcome::Apply {
              out.outcome = OperationOutcome::Applied;
              out.result = row.planned.clone();
          }
      }
      written.sort();
      result.files = written;
      result.outcome = FoldOutcome::Applied;
  }
  ```
  (`cargo fmt` may re-wrap lines; that is fine. The test module is declared in `fold/mod.rs`, not in `write.rs`, so that its file is `fold/write_cases.rs`.)
- `apply_fold` in `apply.rs` keeps its signature, its doc, its edge, and every outcome, code, message, file, address and order it gives today; only these parts of its body become calls:
  1. The result as the plan leaves it: `let mut result = super::write::result_from_plan(&evaluation.plan);`, returned as it is when `evaluation.plan.refused()`.
  2. Step 2 (byte-stability, the Markdown refusal, the output bytes) stays in `apply.rs` and builds, per result document in ascending byte order of `CurrentDocument::path`, one `super::write::FileWrite { document: current.document.clone(), path: current.path.clone(), old: Some(current.bytes.clone()), new: <the output bytes> }`; these are also the kept bytes of its step 4.
  3. Step 3: `if !super::write::check_drift(&project, &files, &evaluation.plan, &mut result) { return Ok(result); }`.
  4. Step 5: `if !super::write::write_in_order(&project, &files) { result.outcome = FoldOutcome::Restored; return Ok(result); }`.
  5. Step 6: the written files are read back and parsed in their form, as today, into a `BTreeMap<String, SpecDoc>` keyed by document (a file that does not read or parse has no entry); `let units = files.iter().flat_map(|file| evaluation.touched.iter().filter(move |unit| unit.document == file.document));` (files in path order, units in fold order); when `super::write::first_mismatch(units, |document| parsed.get(document))` is `Some(unit)`: `super::write::restore(&project, &files);`, `result.outcome = FoldOutcome::Restored;`, `result.diagnostics.push(super::write::mismatch(model.manifest.coordinate(), Some(unit), &files));`, return `Ok(result)`.
  6. Applied: `super::write::finish_applied(&mut result, &evaluation.plan, files.iter().map(|file| file.path.clone()).collect());` then `Ok(result)`.
  The code these calls replace is deleted. The private `wording` of `apply.rs` keeps only `fold-would-reformat` and `unsupported-target-format`; the drift texts now live in `check_drift` and the post-verify texts in `mismatch`, with the same words. Every helper is called by `apply_fold`, so none is dead code before the dialect fold uses them.
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code (`files.get(..written).unwrap_or_default()` is used); `write.rs` starts with `specmark::scope!`; its items are `pub(crate)` and not in `lib.rs`, so no doctest. File budget 600: `write.rs` ends near 170 lines, `apply.rs` shrinks (`wc -l` both). clippy `-D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Run `cargo test -p vibe-requirements --lib change::fold_apply_cases` and `cargo test -p vibe-cli --test cli_change_apply` once and see them pass before any change.
2. Create `write.rs` exactly as decided and add `mod write;` to `fold/mod.rs`.
3. Change `apply_fold` as decided; run the two commands of step 1 again: they pass with no test or assertion edited.
4. Add `#[cfg(test)]` and `mod write_cases;` to `fold/mod.rs` and create `crates/vibe-requirements/src/change/fold/write_cases.rs` exactly:
   ```rust
   //! The write half shared by every fold (PROP-080 FOLD-INPUT-DRIFT, FOLD-WRITE-ORDER, FOLD-POST-VERIFY).

   use std::fs;
   use std::path::Path;

   use vibe_specdoc::doc::SpecDoc;

   use super::apply::FoldOutcome;
   use super::plan::TouchedUnit;
   use super::report::{FOLD_PLAN_PROTOCOL, FoldPlan, OperationOutcome, PlannedOperation};
   use super::write::*;
   use crate::change::Freshness;

   const DOC: &str = "spec://org.acme/auth/openspec/session";
   const SPEC: &str = "openspec/specs/session/spec.md";
   const NEW: &str = "openspec/specs/notifications/spec.md";

   fn row(id: &str, target: &str, outcome: OperationOutcome) -> PlannedOperation {
       PlannedOperation {
           id: id.to_string(),
           class: "replace",
           target: target.to_string(),
           parent: None,
           freshness: Freshness::Fresh,
           outcome,
           code: None,
           base: None,
           current: "absent".to_string(),
           planned: Some(format!("sha256:{}", "a".repeat(64))),
           renamed_to: None,
       }
   }

   fn plan(operations: Vec<PlannedOperation>) -> FoldPlan {
       FoldPlan {
           protocol: FOLD_PLAN_PROTOCOL,
           change: "shorten".to_string(),
           freshness: Freshness::Fresh,
           operations,
           would_drop: Vec::new(),
           diagnostics: Vec::new(),
       }
   }

   /// A project holding `SPEC` = `old\n`, and the two files a fold writes: the
   /// new `NEW` and the changed `SPEC`, in path order.
   fn fixture() -> (tempfile::TempDir, Vec<FileWrite>) {
       let root = tempfile::tempdir().unwrap();
       fs::create_dir_all(root.path().join("openspec/specs/session")).unwrap();
       fs::write(root.path().join(SPEC), "old\n").unwrap();
       let files = vec![
           FileWrite {
               document: "openspec/notifications".to_string(),
               path: NEW.to_string(),
               old: None,
               new: b"created\n".to_vec(),
           },
           FileWrite {
               document: "openspec/session".to_string(),
               path: SPEC.to_string(),
               old: Some(b"old\n".to_vec()),
               new: b"new\n".to_vec(),
           },
       ];
       (root, files)
   }

   fn text(root: &Path, path: &str) -> String {
       fs::read_to_string(root.join(path)).unwrap()
   }

   #[test]
   fn a_created_file_is_written_and_removed_again() {
       let (root, files) = fixture();
       let project = vibe_safefs::Project::open(root.path()).unwrap();
       let plan = plan(vec![row("op-1", &format!("{DOC}#Idle_timeout"), OperationOutcome::Apply)]);
       let mut result = result_from_plan(&plan);
       assert_eq!(result.outcome, FoldOutcome::Refused);
       assert!(check_drift(&project, &files, &plan, &mut result));
       assert!(write_in_order(&project, &files));
       assert_eq!(text(root.path(), NEW), "created\n");
       assert_eq!(text(root.path(), SPEC), "new\n");
       restore(&project, &files);
       assert!(!root.path().join(NEW).exists());
       assert_eq!(text(root.path(), SPEC), "old\n");
   }

   #[test]
   fn drift_refuses_the_apply_rows_of_a_changed_document_in_fold_order() {
       let (root, files) = fixture();
       fs::write(root.path().join(SPEC), "edited\n").unwrap();
       fs::create_dir_all(root.path().join("openspec/specs/notifications")).unwrap();
       fs::write(root.path().join(NEW), "appeared\n").unwrap();
       let project = vibe_safefs::Project::open(root.path()).unwrap();
       let plan = plan(vec![
           row("op-1", &format!("{DOC}#Idle_timeout"), OperationOutcome::Apply),
           row("op-2", "spec://org.acme/auth/openspec/notifications#Daily_digest", OperationOutcome::Apply),
           row("op-3", &format!("{DOC}#Gone"), OperationOutcome::AlreadyApplied),
       ]);
       let mut result = result_from_plan(&plan);
       assert!(!check_drift(&project, &files, &plan, &mut result));
       let rows: Vec<(OperationOutcome, Option<&str>)> =
           result.operations.iter().map(|row| (row.outcome, row.code)).collect();
       assert_eq!(
           rows,
           [
               (OperationOutcome::Refused, Some("stale-base")),
               (OperationOutcome::Refused, Some("stale-base")),
               (OperationOutcome::AlreadyApplied, None),
           ]
       );
       let found: Vec<(Option<&str>, Option<&str>)> = result
           .diagnostics
           .iter()
           .map(|d| (d.file.as_deref(), d.address.as_deref()))
           .collect();
       let session = format!("{DOC}#Idle_timeout");
       assert_eq!(
           found,
           [
               (Some(SPEC), Some(session.as_str())),
               (Some(NEW), Some("spec://org.acme/auth/openspec/notifications#Daily_digest")),
           ]
       );
       assert!(result.diagnostics.iter().all(|d| d.code == "stale-base"
           && d.message == "the file changed after the fold read it"
           && d.fix.as_deref() == Some("run vibe change apply again")));
       assert_eq!(text(root.path(), SPEC), "edited\n");
       assert_eq!(text(root.path(), NEW), "appeared\n");
   }

   #[test]
   fn post_verify_names_the_first_differing_unit_and_an_applied_fold_lists_its_files() {
       let doc: SpecDoc = vibe_specdoc::from_xml(concat!(
           "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
           "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
           "  <title>Session</title>\n",
           "  <Idle_timeout title=\"Idle timeout\">\n",
           "    <p>Ends after 10 minutes.</p>\n",
           "  </Idle_timeout>\n",
           "</spec>\n",
       ))
       .unwrap();
       let digest = vibe_specdoc::unit_digest(&doc.sections[0]);
       let units = vec![
           TouchedUnit { document: "openspec/session".to_string(), id: "Idle_timeout".to_string(), digest: digest.clone() },
           TouchedUnit { document: "openspec/session".to_string(), id: "Gone".to_string(), digest },
       ];
       let read_back = |document: &str| (document == "openspec/session").then_some(&doc);
       assert_eq!(first_mismatch(&units[..1], read_back), None);
       assert_eq!(first_mismatch(&units, read_back).map(|unit| unit.id.as_str()), Some("Gone"));
       assert_eq!(first_mismatch(&units, |_: &str| None).map(|unit| unit.id.as_str()), Some("Idle_timeout"));
       let (_root, files) = fixture();
       let diagnostic = mismatch("org.acme/auth", first_mismatch(&units, read_back), &files);
       assert_eq!(diagnostic.code, "post-verify-mismatch");
       assert_eq!(diagnostic.address.as_deref(), Some("spec://org.acme/auth/openspec/session#Gone"));
       assert_eq!(diagnostic.file.as_deref(), Some(SPEC));
       assert_eq!(diagnostic.fix.as_deref(), Some("report this as a defect; the files were restored"));
       assert_eq!(mismatch("org.acme/auth", None, &files).address, None);
       let plan = plan(vec![
           row("op-1", &format!("{DOC}#Idle_timeout"), OperationOutcome::Apply),
           row("op-2", &format!("{DOC}#Gone"), OperationOutcome::AlreadyApplied),
       ]);
       let mut result = result_from_plan(&plan);
       finish_applied(&mut result, &plan, vec![SPEC.to_string(), "openspec/changes/archive/x/closure.toml".to_string()]);
       assert_eq!(result.outcome, FoldOutcome::Applied);
       assert_eq!(result.files, ["openspec/changes/archive/x/closure.toml", SPEC]);
       assert_eq!(
           (result.operations[0].outcome, result.operations[0].result.clone()),
           (OperationOutcome::Applied, plan.operations[0].planned.clone())
       );
       assert_eq!((result.operations[1].outcome, result.operations[1].result.clone()), (OperationOutcome::AlreadyApplied, None));
   }
   ```
5. Run the check (3 passed), then the two commands of step 1, `cargo test -p vibe-requirements --lib change::`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.
6. `wc -l crates/vibe-requirements/src/change/fold/write.rs crates/vibe-requirements/src/change/fold/apply.rs` (both under 600). Commit the Write list together.

**Not in this entry.** The dialect fold and its closure and archive move (POLY-WRITEBACK-APPLY-5), any change to a native result, code, message or order, an edit of a test of POLY-OVERLAY-APPLY, and moving byte-stability, the Markdown refusal or the native parse out of `apply.rs`.

Entries that write `crates/vibe-requirements/src/change/fold/mod.rs`, `fold/apply.rs` or `fold/write.rs` run one after another.
