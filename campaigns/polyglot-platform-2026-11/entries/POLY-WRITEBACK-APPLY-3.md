# POLY-WRITEBACK-APPLY-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** When nothing in its plan is refused, `plan_dialect_fold` also runs the patch backend of the change's edition on the operations it applies, applies the edits in memory, lowers the result and keeps the edits and the edited tree only when every check holds; otherwise it refuses the `apply` rows of the capability spec concerned with `post-verify-mismatch`, with `duplicate-key` or `unit-rule-violated` when the recipe reports an Error for the planned text (removing the last requirement), with `invalid-text-edit`, or with `unsupported-target-format` when the backend cannot express an operation.

**Write.** `crates/vibe-requirements/src/change/fold/dialect_patch.rs` (new), `crates/vibe-requirements/src/change/fold/dialect.rs`, `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/fold_dialect_patch_cases.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::fold_dialect_patch_cases`

**Depends on.** POLY-WRITEBACK-APPLY-2, POLY-WRITEBACK-OPENSPEC-1, POLY-WRITEBACK-PATCH-1, POLY-OPENSPEC-RULES, POLY-LINK-CHANGES-2

**Read first.**
- `crates/vibe-requirements/src/change/fold/dialect.rs` (POLY-WRITEBACK-APPLY-2): `DialectFold { evaluation, archive, stopped, edits, edited }`, `plan_dialect_fold` and its last statement, `pub(super) fn node_path`.
- `crates/vibe-requirements/src/change/fold/report.rs` (POLY-OVERLAY-PLAN-1): `PlannedOperation { id, class, target, outcome, code, planned, renamed_to, .. }` (`class` is the wire word such as `rename`), `OperationOutcome`, `FoldPlan::refused`.
- `crates/vibe-requirements/src/change/fold/plan.rs` (POLY-OVERLAY-PLAN-1): `TouchedUnit { document, id, digest }` (the document is the key of the document set, `openspec/session`).
- `crates/vibe-requirements/src/change/model/dialect.rs` (POLY-LINK-CHANGES, POLY-WRITEBACK-PINS-2): `DialectChanges::source_of`, `DialectSourceRead { directory, tree, lowered, .. }`, `DialectChange { mount, dialect, edition, lowered, .. }`.
- `crates/vibe-dialect/src/patch.rs` (POLY-WRITEBACK-PATCH-1): `PatchBackend::plan`, `PlannedOperation` (its twelve fields), `PlannedDigest { document, id, digest }`, `verify_patch(recipe, input, before, edits, operations, planned) -> Result<PatchVerification, Vec<Diagnostic>>`, `PatchVerification { edited, lowered, mismatches }`; `crates/vibe-dialect/src/recipe.rs`: `LoweredOperation` (the same fields as `PlannedOperation` plus `base`).
- `crates/vibe-dialect/src/diagnostic.rs`: the constants `DUPLICATE_KEY`, `INVALID_TEXT_EDIT`, `POST_VERIFY_MISMATCH`, `UNIT_RULE_VIOLATED`, `UNSUPPORTED_TARGET_FORMAT`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` section `<patching>`: PLANNED-OPERATION, TEXT-EDIT-RULES, PATCH-POST-VERIFY; `PROP-082-openspec-dialect.xml`: FOLD-PLANNED-RULES, RULE-MISSING-SECTIONS.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY` (the check before writing), `spec://org.vibevm.core/vibevm/common/PROP-081#PLANNED-OPERATION`, `spec://org.vibevm.core/vibevm/common/PROP-081#TEXT-EDIT-RULES` (the fold's refusal), `spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-BACKEND` (the refusal of an operation the backend cannot express) and `spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-RULES`. No status changes in this entry: they change in POLY-WRITEBACK-APPLY-6, where the command runs this check and the check after writing.

**Decisions already made.**
- The check before and after the work: no test module `fold_dialect_patch_cases` exists today, so the filter matches nothing and the wrapper exits 1. After the work three tests run and pass.
- When it runs: as the last step of `plan_dialect_fold`, for a fold that is not stopped and whose plan refused nothing (a plan with a refusal shows the refusals of steps 2 to 6 and does not patch). `dialect.rs` ends `plan_dialect_fold` with `let mut fold = DialectFold { evaluation, archive, stopped: false, edits: Vec::new(), edited: None }; if !fold.evaluation.plan.refused() { super::dialect_patch::patch_fold(read, change, &mut fold); } Some(fold)`.
- The `PlannedOperation`s are those of the rows with outcome `apply`, in fold order, each copied field by field from the `LoweredOperation` with the same `id` (`payload` is the payload unit of the block, which is what the fold planned for an add or a replace). The planned digests are, per `apply` row, the `TouchedUnit` of its target id for `add`, `replace`, `retext` and `move`, and of the id of `renamed_to` for `rename` (none for `remove`), each as a `PlannedDigest` whose `document` is the key without `<mount>/`.
- Refusals, in this order; a row takes the code of the first refusal that names its capability spec. The backend returns diagnostics: the rows of each file a diagnostic names are refused with `UNSUPPORTED_TARGET_FORMAT` (PROP-081 PATCH-BACKEND: "the fold refuses every operation on that document"; only an operation the edition has no text for, or an inconsistency of the plan, leads there; a diagnostic on a delta spec, which is no capability spec, refuses every `apply` row). `verify_patch` returns `Err` (the edits break TEXT-EDIT-RULES): the rows of each file it names are refused with `INVALID_TEXT_EDIT`. Each mismatch of the verification refuses the rows of its file with `POST_VERIFY_MISMATCH`. Each diagnostic of severity `Error` of the edited lowering whose `file` is the path of an edit refuses the rows of that file with `DUPLICATE_KEY` when its code is `duplicate-key` and with `UNIT_RULE_VIOLATED` otherwise (FOLD-PLANNED-RULES; the error may have been in the file before). The rows of a file are the `apply` rows whose target lies in the capability spec `specs/<document>/spec.md` of that path; a diagnostic whose file is no capability spec refuses every `apply` row. A refused row gets `outcome = Refused`, `code = Some(code)` and `planned = None`. The plan carries the diagnostics of the check that refused, each `file` replaced by its node path (`node_path(&source.directory, file)`); no further diagnostic per row is added.
- Kept when nothing was refused: `fold.edits` are the backend's edits and `fold.edited` the edited tree of the verification. `patch_fold` first clears both, so a fold patched again never keeps an old patch. A plan without any `apply` row still patches: the backend returns no edit and the edited tree equals the read tree (FOLD-CLOSURE-FOR-OPENSPEC: such a change still gets its closure and moves to the archive).
- New file `crates/vibe-requirements/src/change/fold/dialect_patch.rs`, declared `mod dialect_patch;` in `fold/mod.rs` with `pub(crate) use dialect_patch::patch_fold;`, exactly:
  ```rust
  //! The patch of a dialect change and its check in memory (PROP-081
  //! #PATCH-POST-VERIFY, #TEXT-EDIT-RULES; PROP-082 #FOLD-PLANNED-RULES): the
  //! edits of the edition's backend are applied and lowered before anything
  //! is written.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY");

  use vibe_dialect::diagnostic::{
      DUPLICATE_KEY, INVALID_TEXT_EDIT, POST_VERIFY_MISMATCH, UNIT_RULE_VIOLATED,
      UNSUPPORTED_TARGET_FORMAT,
  };
  use vibe_dialect::{Diagnostic, PlannedDigest, Severity};

  use super::dialect::{DialectFold, node_path};
  use super::report::OperationOutcome;
  use crate::change::model::split_address;
  use crate::change::{DialectChange, DialectChanges};

  /// Patch the open dialect change `change` of `read` in memory and check the result.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
  pub(crate) fn patch_fold(read: &DialectChanges, change: &DialectChange, fold: &mut DialectFold) {
      fold.edits.clear();
      fold.edited = None;
      let Some(source) = read.source_of(change) else {
          return;
      };
      let (Some(backend), Some(recipe)) = (
          vibe_dialect::patch_backend(&change.dialect, &change.edition),
          vibe_dialect::recipe(&change.dialect, &change.edition),
      ) else {
          return;
      };
      let prefix = format!("{}/", change.mount);
      let mut planned = Vec::new();
      let mut digests = Vec::new();
      for row in fold
          .evaluation
          .plan
          .operations
          .iter()
          .filter(|row| row.outcome == OperationOutcome::Apply)
      {
          let Some(lowered) = change.lowered.operations.iter().find(|op| op.id == row.id) else {
              continue;
          };
          planned.push(vibe_dialect::PlannedOperation {
              id: lowered.id.clone(),
              class: lowered.class,
              document: lowered.document.clone(),
              target: lowered.target.clone(),
              parent: lowered.parent.clone(),
              to_key: lowered.to_key.clone(),
              reason: lowered.reason.clone(),
              heir: lowered.heir.clone(),
              payload: lowered.payload.clone(),
              source: lowered.source.clone(),
              start_line: lowered.start_line,
              end_line: lowered.end_line,
          });
          let address = match row.class {
              "rename" => row.renamed_to.as_deref(),
              "remove" => None,
              _ => Some(row.target.as_str()),
          };
          if let Some((document, Some(id))) = address.and_then(split_address)
              && let Some(unit) = fold
                  .evaluation
                  .touched
                  .iter()
                  .find(|unit| unit.document == document && unit.id == id)
          {
              digests.push(PlannedDigest {
                  document: document.strip_prefix(&prefix).unwrap_or(&document).to_string(),
                  id,
                  digest: unit.digest.clone(),
              });
          }
      }
      let edits = match backend.plan(&source.tree, &planned) {
          Ok(edits) => edits,
          Err(found) => {
              for diagnostic in &found {
                  refuse(fold, &prefix, diagnostic.file.as_deref(), UNSUPPORTED_TARGET_FORMAT);
              }
              record(fold, &source.directory, found);
              return;
          }
      };
      let verification = match vibe_dialect::verify_patch(
          recipe,
          &source.tree,
          &source.lowered,
          &edits,
          &planned,
          &digests,
      ) {
          Ok(verification) => verification,
          Err(found) => {
              for diagnostic in &found {
                  refuse(fold, &prefix, diagnostic.file.as_deref(), INVALID_TEXT_EDIT);
              }
              record(fold, &source.directory, found);
              return;
          }
      };
      for mismatch in &verification.mismatches {
          refuse(fold, &prefix, mismatch.file.as_deref(), POST_VERIFY_MISMATCH);
      }
      record(fold, &source.directory, verification.mismatches.clone());
      let written: Vec<&str> = edits.iter().map(|edit| edit.path.as_str()).collect();
      let rules: Vec<Diagnostic> = verification
          .lowered
          .diagnostics
          .iter()
          .filter(|diagnostic| {
              diagnostic.severity == Severity::Error
                  && diagnostic.file.as_deref().is_some_and(|file| written.contains(&file))
          })
          .cloned()
          .collect();
      for rule in &rules {
          let code = if rule.code == DUPLICATE_KEY { DUPLICATE_KEY } else { UNIT_RULE_VIOLATED };
          refuse(fold, &prefix, rule.file.as_deref(), code);
      }
      record(fold, &source.directory, rules);
      if !fold.evaluation.plan.refused() {
          fold.edits = edits;
          fold.edited = Some(verification.edited);
      }
  }

  /// Refuse with `code` every `apply` row whose target lies in the capability
  /// spec `file` (a path below the declared directory), or every `apply` row
  /// when `file` is no capability spec.
  fn refuse(fold: &mut DialectFold, prefix: &str, file: Option<&str>, code: &'static str) {
      let capability = file
          .and_then(|file| file.strip_prefix("specs/"))
          .and_then(|rest| rest.strip_suffix("/spec.md"));
      for row in &mut fold.evaluation.plan.operations {
          if row.outcome != OperationOutcome::Apply {
              continue;
          }
          let hit = match capability {
              None => true,
              Some(capability) => split_address(&row.target)
                  .is_some_and(|(document, _)| document.strip_prefix(prefix) == Some(capability)),
          };
          if hit {
              row.outcome = OperationOutcome::Refused;
              row.code = Some(code);
              row.planned = None;
          }
      }
  }

  /// Add diagnostics of the check to the plan, each file as a node path.
  fn record(fold: &mut DialectFold, directory: &str, diagnostics: Vec<Diagnostic>) {
      for diagnostic in diagnostics {
          let file = diagnostic.file.as_deref().map(|file| node_path(directory, file));
          fold.evaluation.plan.diagnostics.push(Diagnostic { file, ..diagnostic });
      }
  }
  ```
  (`split_address` is the crate-private helper of `model/documents.rs`; reach it by the path the existing fold modules use if it differs.)
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code; the new file starts with `specmark::scope!`. File budget 600: `dialect_patch.rs` ends near 180 lines, `dialect.rs` grows by about 5 (`wc -l`). clippy `-D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `fold/dialect_patch.rs`, its two lines in `fold/mod.rs`, and the new last statement of `plan_dialect_fold`; add `#[cfg(test)]` and `mod fold_dialect_patch_cases;` to `change/mod.rs`.
2. Create `crates/vibe-requirements/src/change/fold_dialect_patch_cases.rs` with `use super::*;`, `use super::fold::patch_fold;`, `use std::fs;`, the constants `MANIFEST` and `SESSION` with exactly the bytes of the constants of the same names in `crates/vibe-requirements/src/change/dialect_pin_cases.rs` (POLY-WRITEBACK-PINS-2, one OpenSpec row), and:
   ```rust
   const SHORTEN: &str = concat!(
       "## MODIFIED Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 10 minutes without activity.\n", "\n",
       "#### Scenario: Active session is kept\n", "\n",
       "- **WHEN** a request arrives within 10 minutes\n", "- **THEN** the session stays open\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 10 minutes\n", "- **THEN** the session is closed\n",
   );
   const RETIRE: &str = "## REMOVED Requirements\n\n### Requirement: Idle timeout\n**Reason**: No timeout any more.\n";
   const TODAY: &str = "2026-11-30";

   fn read(files: &[(&str, &str)]) -> DialectChanges {
       let root = tempfile::tempdir().unwrap();
       for (path, text) in [("vibe.toml", MANIFEST)].iter().chain(files) {
           let file = root.path().join(path);
           fs::create_dir_all(file.parent().unwrap()).unwrap();
           fs::write(file, text).unwrap();
       }
       read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap()).unwrap()
   }

   fn first(fold: &DialectFold) -> (OperationOutcome, Option<&'static str>) {
       let row = &fold.evaluation.plan.operations[0];
       (row.outcome, row.code)
   }

   fn plan(read: &DialectChanges, id: &str) -> DialectFold {
       let Ok(Named::Dialect(change)) = resolve(read, id) else {
           panic!("{id} names no dialect change");
       };
       plan_dialect_fold(read, change, true, TODAY).unwrap()
   }
   ```
3. Test `a_valid_change_is_patched_in_memory` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]`: `let read = read(&[("openspec/specs/session/spec.md", SESSION), ("openspec/changes/shorten/specs/session/spec.md", SHORTEN)]); let fold = plan(&read, "openspec:shorten");` gives `first(&fold) == (OperationOutcome::Apply, None)`, `fold.edits == vec![vibe_dialect::TextEdit { path: "specs/session/spec.md".into(), start: 0, end: SESSION.len(), replacement: SESSION.replace("15 minutes", "10 minutes").into_bytes() }]`, and the file `specs/session/spec.md` of `fold.edited.as_ref().unwrap()` holds those bytes.
4. Test `the_editions_rules_refuse_the_planned_text` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-RULES")]`: with `[("openspec/specs/session/spec.md", SESSION), ("openspec/changes/retire/specs/session/spec.md", RETIRE)]` `plan(&read, "openspec:retire")` gives `first == (OperationOutcome::Refused, Some("unit-rule-violated"))`, a plan diagnostic with `message == "the Requirements section of this capability spec holds no requirement"` and `file == Some("openspec/specs/session/spec.md".into())`, `fold.edits.is_empty()` and `fold.edited.is_none()`. With the capability spec `format!("{SESSION}\n### Requirement: Idle timeout\n\nThe system SHALL keep a second copy.\n\n#### Scenario: Copy\n\n- a copy\n")` and the change `shorten` (`SHORTEN`), `plan(&read, "openspec:shorten")` gives `first == (OperationOutcome::Refused, Some("duplicate-key"))`.
5. Test `a_patch_that_misses_its_plan_is_refused` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]`: with the files of test 3, `let Ok(Named::Dialect(change)) = resolve(&read, "openspec:shorten") else { panic!("openspec:shorten names no dialect change") };` and `let mut fold = plan_dialect_fold(&read, change, true, TODAY).unwrap();`, set every `fold.evaluation.touched[i].digest` to `format!("sha256:{}", "0".repeat(64))` and call `patch_fold(&read, change, &mut fold)`: `first(&fold) == (OperationOutcome::Refused, Some("post-verify-mismatch"))`, some plan diagnostic has `code == "post-verify-mismatch"`, `message == "the unit `Idle_timeout` of `session` does not have the planned digest after the edits"` and `file == Some("openspec/specs/session/spec.md".into())`, and `fold.edits.is_empty()` and `fold.edited.is_none()`.
6. Run the check (3 passed), then `cargo test -p vibe-requirements --lib change::`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** Writing files, the closure, the archive move and the check after writing (POLY-WRITEBACK-APPLY-5), the command (POLY-WRITEBACK-APPLY-6), a status change, and a second implementation of `apply_edits` or of the unit digest comparison (both are `vibe_dialect`'s).

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `fold/mod.rs`, `fold/dialect.rs` or `fold/dialect_patch.rs` run one after another.
