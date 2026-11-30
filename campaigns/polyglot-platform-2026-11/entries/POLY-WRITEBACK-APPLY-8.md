# POLY-WRITEBACK-APPLY-8

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::close_dialect_change(selected, read, change, today)` closes an open OpenSpec change whose every operation is already applied (for example merged into the capability specs by hand) by writing `closure.toml`, with the change's delta identity and the digests the sections have once the change is archived, and moving the change to `changes/archive/<today>-<name>/` exactly as the fold does; it refuses with one `not-applied` diagnostic per operation that is not applied, with the change's own Error diagnostics, or with `target-exists`, and then writes nothing.

**Write.** `crates/vibe-requirements/src/change/close.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/close_dialect_cases.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::close_dialect_cases`

**Depends on.** POLY-WRITEBACK-APPLY-5, POLY-OVERLAY-CLOSE, POLY-LINK-CHANGES-2

**Read first.**
- `crates/vibe-requirements/src/change/close.rs` (POLY-OVERLAY-CLOSE-2): `CLOSE_PROTOCOL`, `CloseOutcome { Closed, Refused }`, `CloseReport { protocol, change, outcome, path, diagnostics }`, `close_change` and its `not-applied` diagnostic (message `this operation is not applied`, fix `run vibe change apply first`), its imports.
- `crates/vibe-requirements/src/change/fold/dialect.rs` (POLY-WRITEBACK-APPLY-2, -3): `plan_dialect_fold(read, change, allow_unpinned, today) -> Option<DialectFold>`, `DialectFold::stopped`, and how its `finish` hook (POLY-WRITEBACK-APPLY-1, -2) gives an already applied row, as `planned`, the digest of its section once the change is archived.
- `crates/vibe-requirements/src/change/fold/dialect_apply.rs` (POLY-WRITEBACK-APPLY-5): `apply_dialect_fold(selected, read, change, fold) -> Result<FoldResult, ModelError>` (a plan whose rows are all already applied writes no capability spec, then `closure.toml` with the planned digests, then the move).
- `crates/vibe-requirements/src/change/fold/report.rs` and `fold/apply.rs` (POLY-OVERLAY-PLAN-1, POLY-OVERLAY-APPLY-1): `OperationOutcome::AlreadyApplied`, `FoldResult { outcome, files, diagnostics, .. }`, `FoldOutcome::Applied`.
- `crates/vibe-requirements/src/change/model/dialect.rs` (POLY-LINK-CHANGES-1, -2): `DialectChanges { changes, documents, sources }`, `DialectChange`, `Named`, `resolve`; `model/documents.rs`: the crate-private `split_address`, `DocumentSet::get`.
- `crates/vibe-requirements/src/change/fold_dialect_apply_cases.rs` (POLY-WRITEBACK-APPLY-5): the fixture style and the delta identity assertion, to follow.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`: CLOSE-FOR-OPENSPEC, OPENSPEC-DELTA-IDENTITY; `PROP-080-overlay-operations-and-fold.xml`: CLOSURE-RECORD.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC` and `spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-DELTA-IDENTITY` (the closure of `close`). No status changes in this entry: the command is POLY-WRITEBACK-APPLY-9.

**Decisions already made.**
- The check before and after the work: no test module `close_dialect_cases` exists today, so the filter matches nothing and the wrapper exits 1. After the work three tests run and pass.
- One way to archive: `close` of a dialect change is the fold of POLY-WRITEBACK-APPLY-2 to -5 run on a change whose operations are all already applied. It plans with `allow_unpinned` true (a pin decides nothing for an already applied operation, PROP-080 ALREADY-APPLIED), refuses when the plan is stopped (the change's Error diagnostics, or no patch backend, as for `apply`) or when a row is not `already-applied`, and otherwise passes the plan to `apply_dialect_fold`, which writes no capability spec, writes `closure.toml` (its `result` digests are the planned ones: a section's digest once the change lies in the archive, the tombstone for a removed or renamed requirement), moves the directory and checks it, or refuses with `target-exists` or restores.
- The report keeps the native form (`vibe-change-close/1`): `path` is the node path of `closure.toml` after the move when closed, `None` otherwise; on a refusal the diagnostics are those of the stopped plan, the `not-applied` ones, or the result's diagnostics without those of severity Info; a closed report has no diagnostic (the Info `already-applied` of each row is dropped, as the native close reports none).
- Add to `close.rs`, after `close_change`, exactly:
  ```rust
  /// `vibe change close` for an open change of a dialect source (PROP-082
  /// CLOSE-FOR-OPENSPEC): when every operation is already applied, the fold
  /// writes `closure.toml` and moves the change to the archive; otherwise each
  /// operation that is not applied gets `not-applied` and nothing is written.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]
  pub fn close_dialect_change(
      selected: &vibe_workspace::SelectedWorkspace,
      read: &DialectChanges,
      change: &DialectChange,
      today: &str,
  ) -> Result<CloseReport, ModelError> {
      let mut report = CloseReport {
          protocol: CLOSE_PROTOCOL,
          change: change.id.clone(),
          outcome: CloseOutcome::Refused,
          path: None,
          diagnostics: Vec::new(),
      };
      let fold = plan_dialect_fold(read, change, true, today)
          .ok_or_else(|| ModelError::Unavailable(format!("the dialect change {}", change.id)))?;
      if fold.stopped {
          report.diagnostics = fold.evaluation.plan.diagnostics;
          return Ok(report);
      }
      report.diagnostics = fold
          .evaluation
          .plan
          .operations
          .iter()
          .filter(|row| row.outcome != OperationOutcome::AlreadyApplied)
          .map(|row| Diagnostic {
              severity: Severity::Error,
              code: NOT_APPLIED,
              message: "this operation is not applied".to_string(),
              file: split_address(&row.target).and_then(|(document, _)| {
                  read.documents.get(&document).map(|current| current.path.clone())
              }),
              start_line: None,
              end_line: None,
              address: Some(row.target.clone()),
              fix: Some("run vibe change apply first".to_string()),
          })
          .collect();
      if !report.diagnostics.is_empty() {
          return Ok(report);
      }
      let result = apply_dialect_fold(selected, read, change, fold)?;
      report.diagnostics = result
          .diagnostics
          .into_iter()
          .filter(|diagnostic| diagnostic.severity != Severity::Info)
          .collect();
      if result.outcome == FoldOutcome::Applied {
          report.outcome = CloseOutcome::Closed;
          report.path = result.files.into_iter().find(|file| file.ends_with(CLOSURE_FILE));
      }
      Ok(report)
  }
  ```
  Imports added to `close.rs`: `CLOSURE_FILE` from `vibe_core::manifest::change` (unless the file imports it already), and `DialectChange`, `DialectChanges`, `FoldOutcome`, `OperationOutcome`, `apply_dialect_fold`, `plan_dialect_fold` and the crate-private `split_address` by the paths the fold modules use (`super::{..}` through the `pub use` lines of `change/mod.rs`, and `super::model::split_address`). `change/mod.rs` adds `close_dialect_change` to its `pub use close::{..};` line and `#[cfg(test)]` with `mod close_dialect_cases;`.
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code; codes only from `vibe_dialect` constants. File budget 600: `close.rs` grows by about 60 lines (`wc -l`). clippy `-D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add `close_dialect_change`, its imports and the two lines of `change/mod.rs`.
2. Create `crates/vibe-requirements/src/change/close_dialect_cases.rs` with `use super::*;`, `use std::fs;`, `use std::path::Path;`, `use vibe_core::manifest::change::{ClosureRecord, DialectPayload, dialect_delta_identity};`, `use vibe_specdoc::doc::Section;`, the constants `MANIFEST` and `SESSION` of `dialect_pin_cases.rs` and `SHORTEN` of `fold_dialect_patch_cases.rs`, each with exactly the same bytes, and:
   ```rust
   const TIDY_REMOVE: &str = "\n## REMOVED Requirements\n\n### Requirement: Legacy grace\n**Reason**: Replaced by the idle timeout.\n";
   const LEGACY: &str = "## REMOVED Requirements\n\n### Requirement: Old grace\n**Reason**: Gone.\n";
   const TODAY: &str = "2026-11-30";
   const DOC: &str = "spec://org.acme/auth/openspec/session";

   fn put(root: &Path, path: &str, text: &str) {
       let file = root.join(path);
       fs::create_dir_all(file.parent().unwrap()).unwrap();
       fs::write(file, text).unwrap();
   }

   fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       put(root.path(), "vibe.toml", MANIFEST);
       for (path, text) in files {
           put(root.path(), path, text);
       }
       root
   }

   fn read(root: &tempfile::TempDir) -> DialectChanges {
       read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap()).unwrap()
   }

   fn close(root: &tempfile::TempDir, id: &str) -> CloseReport {
       let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
       let read = read_dialect_changes(&selected).unwrap();
       let Ok(Named::Dialect(change)) = resolve(&read, id) else {
           panic!("{id} names no dialect change");
       };
       close_dialect_change(&selected, &read, change, TODAY).unwrap()
   }

   fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
       sections.iter().find_map(|section| {
           if section.id.as_deref() == Some(id) { Some(section) } else { find(&section.sections, id) }
       })
   }
   ```
3. Test `a_change_merged_by_hand_is_closed_and_archived` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]`: `let merged = SESSION.replace("15 minutes", "10 minutes"); let tidy = format!("{SHORTEN}{TIDY_REMOVE}"); let root = project(&[("openspec/specs/session/spec.md", merged.as_str()), ("openspec/changes/tidy-session/specs/session/spec.md", tidy.as_str())]);` and, before closing, `let change = read(&root).changes.into_iter().find(|c| c.id == "tidy-session").unwrap();`. `let report = close(&root, "openspec:tidy-session");` has `outcome == CloseOutcome::Closed`, `path == Some("openspec/changes/archive/2026-11-30-tidy-session/closure.toml".to_string())` and no diagnostic; `openspec/specs/session/spec.md` still holds `merged`; `openspec/changes/tidy-session` does not exist and `openspec/changes/archive/2026-11-30-tidy-session/specs/session/spec.md` holds `tidy`. With `let closure = ClosureRecord::parse_str(&fs::read_to_string(root.path().join("openspec/changes/archive/2026-11-30-tidy-session/closure.toml")).unwrap()).unwrap();` and `let doc = read(&root).documents.get("openspec/session").unwrap().doc.clone();`: `closure.change == "tidy-session"`; the closure operation whose `target == format!("{DOC}#Idle_timeout")` has `result == Some(vibe_specdoc::unit_digest(find(&doc.sections, "Idle_timeout").unwrap()))`; the one whose `target == format!("{DOC}#Legacy_grace")` has `result == Some(vibe_specdoc::unit_digest(find(&doc.sections, "Legacy_grace").unwrap()))`, and that section has `status.as_ref().unwrap().comment == Some("Replaced by the idle timeout.".to_string())` (the tombstone the archive gives); and, with `let block = SHORTEN.lines().skip(2).collect::<Vec<_>>().join("\n");` and the payload of each operation of `change.operations` being `block.as_bytes()` for class `Replace` and `b""` otherwise, `closure.delta_identity == dialect_delta_identity("tidy-session", "org.acme/auth", ".", &items)`.
4. Two more tests:
   - `a_change_that_is_not_applied_is_refused` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]`: on `project(&[("openspec/specs/session/spec.md", SESSION), ("openspec/changes/shorten/specs/session/spec.md", SHORTEN)])`, `close(&root, "openspec:shorten")` has `outcome == CloseOutcome::Refused`, `path == None` and exactly one diagnostic with `severity == Severity::Error`, `code == "not-applied"`, `address == Some(format!("{DOC}#Idle_timeout"))`, `file == Some("openspec/specs/session/spec.md".to_string())` and `fix == Some("run vibe change apply first".to_string())`; `openspec/changes/shorten` exists without `closure.toml` and `openspec/changes/archive` does not exist. On a project with the merged capability spec, the change `shorten` and the empty directory `openspec/changes/archive/2026-11-30-shorten` created first, `close(&root, "openspec:shorten")` is `Refused` with a last diagnostic of code `target-exists`, and `openspec/changes/shorten` still exists. On `project(&[("openspec/specs/session/spec.md", SESSION), ("openspec/changes/broken/specs/spec.md", "## ADDED Requirements\n")])`, `close(&root, "openspec:broken")` is `Refused` and its first diagnostic has `severity == Severity::Error` and `code == "unsupported-construct"`.
   - `an_archive_without_a_closure_is_closed_space` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CLOSE-FOR-OPENSPEC")]`: on `project(&[("openspec/specs/session/spec.md", SESSION), ("openspec/changes/archive/2026-01-01-legacy/specs/session/spec.md", LEGACY)])`, `read(&root).sources[0].lowered.changes` has an element with `name == "2026-01-01-legacy"` and `space == vibe_dialect::Space::Closed`, and `read(&root).changes` is empty (an archived change is not open, whatever closure it has).
5. Run the check (3 passed), then `cargo test -p vibe-requirements --lib change::` (the native `close_cases` stay green), `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** The command (POLY-WRITEBACK-APPLY-9), a second archive writer next to `apply_dialect_fold`, a closure for a Spec Kit feature (its edition has no patch backend, so its close is refused like its fold), and a status change.

Entries that write `crates/vibe-requirements/src/change/close.rs` or `crates/vibe-requirements/src/change/mod.rs` run one after another.
