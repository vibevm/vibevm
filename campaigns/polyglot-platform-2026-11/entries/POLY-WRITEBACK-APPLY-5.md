# POLY-WRITEBACK-APPLY-5

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::apply_dialect_fold(selected, read, change, fold)` writes the patched capability specs of an OpenSpec change in path order (creating a new capability with its directories), then `closure.toml` with the change's delta identity and planned digests, then moves the change directory to `changes/archive/<archive name>/`, lowers the files again and compares every touched unit; it refuses before any write when the archive directory exists (`target-exists`) or a file changed since it was read (`stale-base`), and puts every file and the directory back (`restored`) when a write, the move or the comparison fails.

**Write.** `crates/vibe-requirements/src/change/fold/dialect_apply.rs` (new), `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/fold_dialect_apply_cases.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::fold_dialect_apply_cases`

**Depends on.** POLY-WRITEBACK-APPLY-10, POLY-WRITEBACK-APPLY-3, POLY-WRITEBACK-APPLY-4, POLY-OVERLAY-APPLY, POLY-OVERLAY-CLOSE, POLY-LINK-CHANGES-2

**Read first.**
- `crates/vibe-requirements/src/change/fold/write.rs` (POLY-WRITEBACK-APPLY-10): `FileWrite { document, path, old, new }`, `result_from_plan`, `check_drift`, `write_in_order`, `restore`, `first_mismatch`, `mismatch`, `finish_applied` — the write half that `apply_fold` already uses.
- `crates/vibe-requirements/src/change/fold/dialect.rs` and `fold/dialect_patch.rs` (POLY-WRITEBACK-APPLY-2, -3): `DialectFold { evaluation, archive, stopped, edits, edited }`, `plan_dialect_fold`, `pub(super) fn node_path(directory, file)`.
- `crates/vibe-requirements/src/change/fold/apply.rs` and `fold/report.rs` (POLY-OVERLAY-APPLY-1, POLY-OVERLAY-PLAN-1): `FoldOutcome { Applied, Refused, Restored }`, `FoldResult { protocol, change, outcome, operations, files, diagnostics }`, `FoldPlan`, `PlannedOperation { id, planned, .. }`.
- `crates/vibe-requirements/src/change/model/dialect.rs` (POLY-LINK-CHANGES, POLY-WRITEBACK-PINS-2): `read_dialect_changes`, `DialectChanges::{source_of, documents}`, `DialectChange { id, mount, directory, operations, lowered, .. }`, `DialectSourceRead { directory, coordinate, tree, .. }`; `model/documents.rs`: `DocumentSet::get`, `CurrentDocument::doc`.
- `crates/vibe-core/src/manifest/change/closure.rs` (POLY-OVERLAY-CLOSE-1): `CLOSURE_FILE`, `ClosureRecord { change, delta_identity, operations }`, `ClosureOperation { id, target, base, result }`, `render`, `parse_str`; `pins.rs` (POLY-WRITEBACK-APPLY-4): `DialectPayload`, `dialect_delta_identity`.
- `crates/vibe-dialect/src/openspec/patch.rs` (POLY-WRITEBACK-OPENSPEC-1): `block_text(input, source, start_line, end_line) -> Option<String>`.
- `crates/vibe-safefs/src/file/project_methods.rs`: `Project::open(root)`, `write_atomic(relative, bytes)` (creates missing parents), `remove_file(relative)`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`: FOLD-CLOSURE-FOR-OPENSPEC, ARCHIVE-MOVE, OPENSPEC-DELTA-IDENTITY, PATCH-NEW-CAPABILITY; `PROP-080-overlay-operations-and-fold.xml`: FOLD-POST-VERIFY, CLOSURE-RECORD.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC`, `#ARCHIVE-MOVE`, `#OPENSPEC-DELTA-IDENTITY`, `#PATCH-NEW-CAPABILITY` (the fold creates the file and its directories) and `#PINS-FILE` (the pins move with the change) of PROP-082, and `spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY` (the check after writing). No status changes in this entry: they change in POLY-WRITEBACK-APPLY-6, where the command runs the whole fold.

**Decisions already made.**
- The check before and after the work: no test module `fold_dialect_apply_cases` exists today, so the filter matches nothing and the wrapper exits 1. After the work four tests run and pass on Unix (the fourth is `#[cfg(unix)]`; elsewhere three).
- One fold (planner decision of 2026-11-30): the result as the plan leaves it, the drift check, the ordered write with its restore, the comparison after writing and the rows of an applied fold are the helpers of `fold/write.rs` (POLY-WRITEBACK-APPLY-10), which `apply_fold` also calls. This file adds only what the dialect fold has and the native one does not: the files of the patch, the archive check, the closure, the archive move, the read after writing through the recipe, and the undo of the move and the closure. It writes no drift, write, restore or comparison loop of its own.
- The result starts as `result_from_plan(plan)`. A stopped fold or a refused plan returns it as it is.
- The archive check (ARCHIVE-MOVE): the archive directory is `node_path(source.directory, "changes/archive/<fold.archive>")`; when anything exists at that path (`std::fs::symlink_metadata(..).is_ok()`), the result is refused with one more diagnostic `Diagnostic { severity: Severity::Error, code: TARGET_EXISTS, message: format!("the archive directory `{archive}` exists already, so the change cannot be archived"), file: Some(archive), start_line: None, end_line: None, address: None, fix: Some("rename or remove that archive directory, then apply again".into()) }`, and its rows stay as the plan made them (an `apply` row of a refused result was not written, PROP-080 FOLD-OUTCOME-WORDS).
- The files to write are one `FileWrite` per edit of the fold whose new bytes (from `fold.edited`) differ from the bytes the read gave (from `source.tree`; `old: None` for a new capability): `document` is `<mount>/<capability>` of its path `specs/<capability>/spec.md` (the empty capability for any other path, which no row names), `path` its node path; sorted in ascending byte order of `path`. A file whose bytes would not change is not written (FOLD-ALREADY-APPLIED, PATCH-POST-VERIFY).
- Writing (FOLD-CLOSURE-FOR-OPENSPEC, FOLD-WRITE-ORDER): `check_drift`, then `write_in_order` of the capability specs; then `closure.toml` in the change directory, a `ClosureRecord` whose `change` is the change name, whose `delta_identity` is `dialect_delta_identity(change name, source.coordinate, selected.selected.as_str(), items)` with one `DialectPayload` per operation of the change (payload: for `add` and `replace` the `block_text` of its `LoweredOperation`, with the whitespace at its end removed; empty otherwise), and one `ClosureOperation { id, target, base: op.base.as_wire().map(str::to_string), result: <the planned digest of its row> }` per operation; then the move, `std::fs::create_dir_all` of the parent of the archive directory and one `std::fs::rename` of the whole change directory (vibe-safefs has no portable directory rename: its `rename_child_noreplace_to` runs on Windows only; PROP-082 asks for one rename and an undo when it fails).
- No link is followed by the move. `std::fs::create_dir_all` and `std::fs::rename` follow symbolic links, and the held no-follow walker only leaves a link out of the read, so a `changes/archive` that is a symbolic link would send the change directory out of the project. Before the move, when `changes/archive` below the declared directory is a symbolic link (`std::fs::symlink_metadata(..)` gives `file_type().is_symlink()`), the move counts as failed: the fold is undone and the outcome is `restored` (PROP-082 ARCHIVE-MOVE: when the move fails, the fold is undone). The change directory itself and the declared directory are real directories, because the walker read the change through them.
- The check after writing (PROP-080 FOLD-POST-VERIFY, PROP-081 PATCH-POST-VERIFY): `read_dialect_changes(selected)` reads and lowers the files again, and `first_mismatch(&fold.evaluation.touched, <the document of after.documents for a key>)` compares every touched unit (the planned tombstones included) in fold order. A failed read, or a unit that differs, undoes everything and adds `mismatch(&source.coordinate, <that unit, or none after a failed read>, &files)`.
- Undo, in reverse order (FOLD-CLOSURE-FOR-OPENSPEC): the directory is renamed back, `closure.toml` is removed, and `restore(&project, &files)` gives each written capability spec its old bytes or removes it when the fold created it (its new directories stay). Errors of the undo are ignored. The outcome is `restored`, `files` stays empty, and the `apply` rows stay `apply` with `result: None`.
- Applied: `finish_applied` with the node paths of the written capability specs and `<archive directory>/closure.toml`. A change with no operation to apply writes no capability spec and still gets its closure and moves to the archive.
- New file `crates/vibe-requirements/src/change/fold/dialect_apply.rs`, declared `mod dialect_apply;` in `fold/mod.rs` with `pub use dialect_apply::apply_dialect_fold;` (also added to the `pub use fold::{..};` line of `change/mod.rs`), exactly:
  ```rust
  //! Writing the fold of a dialect change (PROP-082 FOLD-CLOSURE-FOR-OPENSPEC,
  //! ARCHIVE-MOVE): the capability specs through the write half that every
  //! fold shares (`super::write`), then the closure, the archive move, the
  //! check after writing through the recipe, and the undo.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC");

  use vibe_core::manifest::change::{
      CLOSURE_FILE, ClosureOperation, ClosureRecord, DialectPayload, OperationClass,
      dialect_delta_identity,
  };
  use vibe_dialect::diagnostic::TARGET_EXISTS;
  use vibe_dialect::{Diagnostic, Severity};
  use vibe_safefs::Project;

  use super::apply::{FoldOutcome, FoldResult};
  use super::dialect::{DialectFold, node_path};
  use super::report::FoldPlan;
  use super::write::{
      FileWrite, check_drift, finish_applied, first_mismatch, mismatch, restore, result_from_plan,
      write_in_order,
  };
  use crate::change::{DialectChange, DialectChanges, DialectSourceRead, ModelError, read_dialect_changes};

  /// Write the planned fold of the open dialect change `change` of `read`
  /// and verify it.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC")]
  pub fn apply_dialect_fold(
      selected: &vibe_workspace::SelectedWorkspace,
      read: &DialectChanges,
      change: &DialectChange,
      fold: DialectFold,
  ) -> Result<FoldResult, ModelError> {
      let plan = &fold.evaluation.plan;
      let mut result = result_from_plan(plan);
      if fold.stopped || plan.refused() {
          return Ok(result);
      }
      let unavailable = || ModelError::Unavailable(format!("the dialect change {}", change.id));
      let source = read.source_of(change).ok_or_else(unavailable)?;
      let edited = fold.edited.as_ref().ok_or_else(unavailable)?;
      let root = &selected.selected_root;
      let archive = node_path(&source.directory, &format!("changes/archive/{}", fold.archive));
      if std::fs::symlink_metadata(root.join(&archive)).is_ok() {
          result.diagnostics.push(Diagnostic {
              severity: Severity::Error,
              code: TARGET_EXISTS,
              message: format!("the archive directory `{archive}` exists already, so the change cannot be archived"),
              file: Some(archive),
              start_line: None,
              end_line: None,
              address: None,
              fix: Some("rename or remove that archive directory, then apply again".to_string()),
          });
          return Ok(result);
      }
      let mut files: Vec<FileWrite> = fold
          .edits
          .iter()
          .filter_map(|edit| {
              let new = edited.files.iter().find(|file| file.path == edit.path)?.bytes.clone();
              let old = source.tree.files.iter().find(|file| file.path == edit.path).map(|file| file.bytes.clone());
              let capability = edit
                  .path
                  .strip_prefix("specs/")
                  .and_then(|rest| rest.strip_suffix("/spec.md"))
                  .unwrap_or_default();
              (old.as_ref() != Some(&new)).then(|| FileWrite {
                  document: format!("{}/{capability}", change.mount),
                  path: node_path(&source.directory, &edit.path),
                  old,
                  new,
              })
          })
          .collect();
      files.sort_by(|a, b| a.path.cmp(&b.path));
      let project = Project::open(root).map_err(|_| ModelError::Unavailable("selected node".to_string()))?;
      if !check_drift(&project, &files, plan, &mut result) {
          return Ok(result);
      }
      if !write_in_order(&project, &files) {
          result.outcome = FoldOutcome::Restored;
          return Ok(result);
      }
      let closure = format!("{}/{CLOSURE_FILE}", change.directory);
      let record = closure_record(change, source, selected.selected.as_str(), plan);
      if project.write_atomic(&closure, record.render().as_bytes()).is_err() {
          restore(&project, &files);
          result.outcome = FoldOutcome::Restored;
          return Ok(result);
      }
      let from = root.join(&change.directory);
      let to = root.join(&archive);
      // std::fs follows links: a `changes/archive` that is a link is never entered.
      let parent = root.join(node_path(&source.directory, "changes/archive"));
      let linked = std::fs::symlink_metadata(&parent).is_ok_and(|meta| meta.file_type().is_symlink());
      let moved = if linked {
          Err(std::io::Error::other("changes/archive is a symbolic link"))
      } else {
          std::fs::create_dir_all(&parent).and_then(|()| std::fs::rename(&from, &to))
      };
      if moved.is_err() {
          let _ = project.remove_file(&closure);
          restore(&project, &files);
          result.outcome = FoldOutcome::Restored;
          return Ok(result);
      }
      let after = read_dialect_changes(selected).ok();
      let failed = match &after {
          None => Some(None),
          Some(after) => first_mismatch(&fold.evaluation.touched, |document| {
              after.documents.get(document).map(|current| &current.doc)
          })
          .map(Some),
      };
      if let Some(unit) = failed {
          let _ = std::fs::rename(&to, &from);
          let _ = project.remove_file(&closure);
          restore(&project, &files);
          result.outcome = FoldOutcome::Restored;
          result.diagnostics.push(mismatch(&source.coordinate, unit, &files));
          return Ok(result);
      }
      let mut written: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
      written.push(format!("{archive}/{CLOSURE_FILE}"));
      finish_applied(&mut result, plan, written);
      Ok(result)
  }

  /// The closure of the change (PROP-080 CLOSURE-RECORD, PROP-082
  /// OPENSPEC-DELTA-IDENTITY): its delta identity, and per operation its pin
  /// and the planned digest of its row.
  fn closure_record(change: &DialectChange, source: &DialectSourceRead, node: &str, plan: &FoldPlan) -> ClosureRecord {
      let texts: Vec<(String, String)> = change
          .lowered
          .operations
          .iter()
          .map(|op| {
              let text = match op.class {
                  OperationClass::Add | OperationClass::Replace => {
                      vibe_dialect::openspec::patch::block_text(&source.tree, &op.source, op.start_line, op.end_line)
                          .map(|text| text.trim_end().to_string())
                          .unwrap_or_default()
                  }
                  _ => String::new(),
              };
              (op.id.clone(), text)
          })
          .collect();
      let items: Vec<DialectPayload<'_>> = change
          .operations
          .iter()
          .map(|op| DialectPayload {
              operation: op,
              payload: texts
                  .iter()
                  .find(|(id, _)| *id == op.id)
                  .map(|(_, text)| text.as_bytes())
                  .unwrap_or_default(),
          })
          .collect();
      ClosureRecord {
          change: change.id.clone(),
          delta_identity: dialect_delta_identity(&change.id, &source.coordinate, node, &items),
          operations: change
              .operations
              .iter()
              .map(|op| ClosureOperation {
                  id: op.id.clone(),
                  target: op.target.clone(),
                  base: op.base.as_wire().map(str::to_string),
                  result: plan.operations.iter().find(|row| row.id == op.id).and_then(|row| row.planned.clone()),
              })
              .collect(),
      }
  }
  ```
  (`cargo fmt` may re-wrap the long lines.)
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code; the new file starts with `specmark::scope!`; `std::fs` is used for the archive directory only (the reads and the writes of files go through `vibe_safefs::Project`, inside the helpers of `write.rs`). File budget 600: `dialect_apply.rs` ends near 190 lines (`wc -l`). clippy `-D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `fold/dialect_apply.rs` and its re-exports; add `#[cfg(test)]` and `mod fold_dialect_apply_cases;` to `change/mod.rs`.
2. Create `crates/vibe-requirements/src/change/fold_dialect_apply_cases.rs` with `use super::*;`, `use std::fs;`, `use vibe_core::manifest::change::{ClosureRecord, DialectPayload, dialect_delta_identity};`, the constants `MANIFEST` and `SESSION` of `dialect_pin_cases.rs` (POLY-WRITEBACK-PINS-2), `SHORTEN` of `fold_dialect_patch_cases.rs` (POLY-WRITEBACK-APPLY-3) and `NOTIFY` of `fold_dialect_cases.rs` (POLY-WRITEBACK-APPLY-2), each with exactly the same bytes, and:
   ```rust
   /// The capability spec that `NOTIFY` creates (PROP-082 PATCH-NEW-CAPABILITY).
   const CREATED: &str = concat!(
       "# notifications Specification\n", "\n", "## Purpose\n", "\n",
       "Notifications tell a user about activity on the account, once a day at most.\n", "\n",
       "## Requirements\n", "\n", "### Requirement: Daily digest\n",
       "The system SHALL send one digest per day.\n", "#### Scenario: Activity happened\n",
       "- a digest is sent\n",
   );
   const TODAY: &str = "2026-11-30";
   const DOC: &str = "spec://org.acme/auth/openspec/session";

   fn put(root: &tempfile::TempDir, path: &str, text: &str) {
       let file = root.path().join(path);
       fs::create_dir_all(file.parent().unwrap()).unwrap();
       fs::write(file, text).unwrap();
   }

   fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       put(&root, "vibe.toml", MANIFEST);
       put(&root, "openspec/specs/session/spec.md", SESSION);
       for (path, text) in files {
           put(&root, path, text);
       }
       root
   }

   fn text(root: &tempfile::TempDir, path: &str) -> String {
       fs::read_to_string(root.path().join(path)).unwrap()
   }

   /// Plan and apply the change that `id` names; `tamper` runs on the plan first.
   fn fold(root: &tempfile::TempDir, id: &str, tamper: impl FnOnce(&mut DialectFold)) -> FoldResult {
       let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
       let read = read_dialect_changes(&selected).unwrap();
       let Ok(Named::Dialect(change)) = resolve(&read, id) else {
           panic!("{id} names no dialect change");
       };
       let mut planned = plan_dialect_fold(&read, change, true, TODAY).unwrap();
       tamper(&mut planned);
       apply_dialect_fold(&selected, &read, change, planned).unwrap()
   }

   fn zero(fold: &mut DialectFold) {
       for unit in &mut fold.evaluation.touched {
           unit.digest = format!("sha256:{}", "0".repeat(64));
       }
   }
   ```
3. Test `a_fold_writes_specs_closure_and_archive` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC")]`: `let root = project(&[("openspec/changes/shorten/specs/session/spec.md", SHORTEN)]);` and, before folding, `let read = read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap()).unwrap(); let change = read.changes.iter().find(|c| c.id == "shorten").unwrap().clone();`. `let result = fold(&root, "openspec:shorten", |_| {});` gives `outcome == FoldOutcome::Applied`, `files == ["openspec/changes/archive/2026-11-30-shorten/closure.toml", "openspec/specs/session/spec.md"]`, `operations[0].outcome == OperationOutcome::Applied`; the capability spec equals `SESSION.replace("15 minutes", "10 minutes")`; `openspec/changes/shorten` no longer exists and `openspec/changes/archive/2026-11-30-shorten/specs/session/spec.md` equals `SHORTEN`. With `let idle = vibe_specdoc::unit_digest(<live_unit "{DOC}#Idle_timeout" of the documents of a new read>)` and `let closure = ClosureRecord::parse_str(&text(&root, "openspec/changes/archive/2026-11-30-shorten/closure.toml")).unwrap();`: `closure.change == "shorten"`, `closure.operations[0].base == None`, `closure.operations[0].result == Some(idle.clone())`, `result.operations[0].result == Some(idle)`, and `closure.delta_identity == dialect_delta_identity("shorten", "org.acme/auth", ".", &[DialectPayload { operation: &change.operations[0], payload: SHORTEN.lines().skip(2).collect::<Vec<_>>().join("\n").as_bytes() }])` (bind the joined text to a variable first). Then put `openspec/changes/again/specs/session/spec.md` = `SHORTEN` (already applied now) and `fold(&root, "openspec:again", |_| {})` gives `outcome == FoldOutcome::Applied`, `operations[0].outcome == OperationOutcome::AlreadyApplied`, `files == ["openspec/changes/archive/2026-11-30-again/closure.toml"]`, and the capability spec is unchanged.
4. Test `an_existing_archive_or_a_changed_file_refuses_the_fold` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-MOVE")]`: on `project(&[("openspec/changes/shorten/specs/session/spec.md", SHORTEN)])` with the empty directory `openspec/changes/archive/2026-11-30-shorten` created first: `fold(&root, "openspec:shorten", |_| {})` has `outcome == FoldOutcome::Refused` and a last diagnostic with `code == "target-exists"`, `file == Some("openspec/changes/archive/2026-11-30-shorten".into())` and `message == "the archive directory `openspec/changes/archive/2026-11-30-shorten` exists already, so the change cannot be archived"`; the capability spec still equals `SESSION` and `openspec/changes/shorten` still exists. On a fresh project of the same files: `fold(&root, "openspec:shorten", |_| { put(&root, "openspec/specs/session/spec.md", &format!("{SESSION}\nEdited after the plan.\n")) })` (the closure writes the file between plan and apply) has `outcome == FoldOutcome::Refused`, `operations[0].code == Some("stale-base")` and a diagnostic with `message == "the file changed after the fold read it"`; the capability spec holds the edited text and no `closure.toml` exists below `openspec/changes/shorten`. Then test `an_archive_behind_a_link_is_never_entered` with `#[cfg(unix)]` and the same `verifies` edge: on `project(&[("openspec/changes/shorten/specs/session/spec.md", SHORTEN)])`, with `let outside = tempfile::tempdir().unwrap();` and `std::os::unix::fs::symlink(outside.path(), root.path().join("openspec/changes/archive")).unwrap();`, `fold(&root, "openspec:shorten", |_| {})` has `outcome == FoldOutcome::Restored` and empty `files`; the capability spec equals `SESSION`; `openspec/changes/shorten/specs/session/spec.md` still equals `SHORTEN` and `openspec/changes/shorten/closure.toml` does not exist; `fs::read_dir(outside.path()).unwrap().count() == 0`.
5. Test `a_new_capability_and_a_failed_check_after_writing` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-POST-VERIFY")]`: on `project(&[("openspec/changes/shorten/specs/session/spec.md", SHORTEN), ("openspec/changes/add-notifications/specs/notifications/spec.md", NOTIFY)])`: `fold(&root, "openspec:shorten", zero)` and then `fold(&root, "openspec:add-notifications", zero)` each have `outcome == FoldOutcome::Restored`, empty `files`, `operations[0].outcome == OperationOutcome::Apply`, and a diagnostic with `code == "post-verify-mismatch"` and `fix == Some("report this as a defect; the files were restored".into())` (for `shorten` also `address == Some(format!("{DOC}#Idle_timeout"))`); afterwards the capability spec equals `SESSION`, `openspec/specs/notifications/spec.md` does not exist, both change directories are back below `openspec/changes/` without `closure.toml`, and `openspec/changes/archive` holds neither archive. Then `fold(&root, "openspec:add-notifications", |_| {})` has `outcome == FoldOutcome::Applied`, `files == ["openspec/changes/archive/2026-11-30-add-notifications/closure.toml", "openspec/specs/notifications/spec.md"]`, and the new file equals `CREATED`.
6. Run the check (4 passed on Unix), then `cargo test -p vibe-requirements --lib change::`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** The command (POLY-WRITEBACK-APPLY-6), `vibe change close` (POLY-WRITEBACK-APPLY-8, -9), writing a lowered document or the mirror, folding a native change through this function, a portable directory rename in `vibe-safefs`, any link check beyond `changes/archive`, and any drift, write, restore or comparison loop of its own (they are the helpers of POLY-WRITEBACK-APPLY-10).

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `fold/mod.rs` or `fold/dialect_apply.rs` run one after another.
