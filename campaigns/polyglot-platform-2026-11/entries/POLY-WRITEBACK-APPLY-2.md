# POLY-WRITEBACK-APPLY-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::plan_dialect_fold(read, change, allow_unpinned, today)` plans an open OpenSpec change, named by `resolve` (POLY-LINK-CHANGES-2), on its current documents with a skeleton document for every capability that has no capability spec, replaces the tombstones of each planned document by those the archive gives once the change lies in it (so a planned tombstone has the digest the recipe derives), names the archive directory `<today>-<name>`, and stops with no operation when the change directory holds an Error or the edition has no patch backend.

**Write.** `crates/vibe-requirements/src/change/fold/dialect.rs` (new), `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/fold_dialect_cases.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::fold_dialect_cases`

**Depends on.** POLY-WRITEBACK-APPLY-1, POLY-WRITEBACK-PINS-2, POLY-WRITEBACK-OPENSPEC-2, POLY-OPENSPEC-ARCHIVE, POLY-LINK-CHANGES-2

**Read first.**
- `crates/vibe-requirements/src/change/fold/plan.rs` and `fold/input.rs` (POLY-OVERLAY-PLAN, POLY-WRITEBACK-APPLY-1): `plan_input`, `FoldInput::dialect`, the field `FoldInput::finish` (run on every planned document that an operation names, before the plan takes its digests), `FoldEvaluation { plan, documents, touched }`, `TouchedUnit { document, id, digest }`.
- `crates/vibe-requirements/src/change/fold/report.rs` (POLY-OVERLAY-PLAN-1): `FOLD_PLAN_PROTOCOL`, `FoldPlan { protocol, change, freshness, operations, would_drop, diagnostics }`, `PlannedOperation { id, outcome, target, planned, .. }`, `OperationOutcome`.
- `crates/vibe-requirements/src/change/model/dialect.rs` (POLY-LINK-CHANGES, POLY-WRITEBACK-PINS-2): `resolve` and `Named` (the one rule that names a change; the tests use it), `DialectChanges { changes, documents, sources }`, `DialectChanges::source_of`, `DialectChange { id, dialect, edition, mount, directory, diagnostics, lowered, .. }`, `DialectSourceRead { directory, tree, lowered, .. }`.
- `crates/vibe-requirements/src/change/model/documents.rs` (POLY-OVERLAY-MODEL-2): `DocumentSet { documents, .. }` (derives `Clone`), `CurrentDocument { document, path, form, bytes, doc }`, `DocumentForm`, and the crate-private `is_tombstone` re-exported from `model.rs`.
- `crates/vibe-dialect/src/openspec/archive.rs` (exists once POLY-OPENSPEC-ARCHIVE is done): `pub fn fates(capability: &str, changes: &[LoweredChange]) -> BTreeMap<String, Fate>` (the closed changes in byte order of their names) and `pub fn add_tombstones(doc: &mut SpecDoc, fates: &BTreeMap<String, Fate>)` (sorted tombstones appended to the section `Requirements`, `ref` `#<id>`).
- `crates/vibe-dialect/src/openspec/patch.rs` (POLY-WRITEBACK-OPENSPEC-2): `new_capability_text(input, change, capability) -> String`; `crates/vibe-dialect/src/openspec/baseline.rs`: `lower_capability_spec(lexed, file, capability) -> (CapabilitySpec, Vec<Diagnostic>)`; `crates/vibe-dialect/src/openspec/lex.rs`: `lex`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<fold>`: FOLD-CURRENT-DOCUMENTS, CHANGE-ERRORS-STOP-THE-FOLD, FOLD-PLANNED-DOCUMENTS; `<archive>`: TOMBSTONES-FROM-ARCHIVE, TOMBSTONE-SECTIONS; `<patch>`: ARCHIVE-MOVE (the archive name), PATCH-NEW-CAPABILITY.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CURRENT-DOCUMENTS`, `spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS`, `spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-ERRORS-STOP-THE-FOLD`, `spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-MOVE` (the name) and `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-DIALECT` (an edition without a backend). No status changes in this entry: the command that uses the plan is POLY-WRITEBACK-APPLY-6.

**Decisions already made.**
- The check before and after the work: no test module `fold_dialect_cases` exists today, so the filter matches nothing and the wrapper exits 1. After the work three tests run and pass.
- A change that cannot be folded at all is `stopped`: its plan lists no operation, has the freshness `unknown` and carries the reasons as diagnostics. Two reasons, checked in this order: the change's own diagnostics hold at least one of severity `Error` (CHANGE-ERRORS-STOP-THE-FOLD; the plan carries exactly those Error diagnostics, in their order, with their node paths); the edition has no patch backend (`vibe_dialect::patch_backend(dialect, edition)` is `None`, PROP-080 FOLD-WRITE-DIALECT; a Spec Kit feature is never folded), with one diagnostic `Diagnostic { severity: Severity::Error, code: UNSUPPORTED_TARGET_FORMAT, message: format!("the dialect edition `{}/{}` has no patch backend, so its changes are not folded", change.dialect, change.edition), file: Some(change.directory.clone()), start_line: None, end_line: None, address: None, fix: None }`.
- The archive name (ARCHIVE-MOVE): the change name itself when its first 11 characters are four ASCII digits, `-`, two digits, `-`, two digits, `-`; otherwise `<today>-<name>`. `today` is the UTC date `YYYY-MM-DD` that the command reads once and passes in (this crate reads no clock).
- The skeleton documents (FOLD-CURRENT-DOCUMENTS) exist only inside this plan: a clone of `read.documents` gains, for every distinct `document` of `change.lowered.operations` whose key `<mount>/<document>` the set does not hold, the `CurrentDocument { document: key, path: <node path of specs/<document>/spec.md>, form: DocumentForm::Markdown, bytes: <the skeleton bytes>, doc: <the doc of lower_capability_spec of lex(skeleton)> }`, the skeleton being `new_capability_text(&source.tree, &change.id, document)`. `read.documents` itself never changes. Only an edition with a patch backend reaches this point, and in this campaign that is `openspec/2.2`, whose functions are called directly.
- The planned tombstones (FOLD-PLANNED-DOCUMENTS, TOMBSTONE-SECTIONS) are put in place by the `finish` hook of `FoldInput` (POLY-WRITEBACK-APPLY-1), so the planned and touched digests that `plan_input` returns are final and this entry recomputes none (planner decision of 2026-11-30). `finish`, on a planned document whose key starts with `<mount>/`, removes every tombstone (a section whose status state is `void`) that is a direct child of its section `Requirements` or a top-level section, then calls `archive::add_tombstones(doc, &archive::fates(<key without "<mount>/">, &closed))`, where `closed` is every `LoweredChange` of `source.lowered.changes` with `space == Space::Closed`, plus a clone of `change.lowered` with `space = Space::Closed` and `name = <archive name>`. `plan_input` runs `finish` on every working document that an operation names, also when no operation on it is applied, so an already applied `remove` or `rename` there gets as `planned` the digest of the tombstone the archive will give (PROP-080 CLOSURE-RECORD: the section that has the target id once the change is archived; `vibe change close` relies on it). So the planned tombstone of a rename or a removal has exactly the bytes the recipe derives after the archive move, `ref` `#<id>` included.
- New file `crates/vibe-requirements/src/change/fold/dialect.rs`, declared `mod dialect;` in `fold/mod.rs` with `pub use dialect::{DialectFold, archive_name, plan_dialect_fold};` (the same names join the `pub use fold::{..};` line of `change/mod.rs`), exactly:
  ```rust
  //! The fold of a dialect change (PROP-082 section 9): its current documents,
  //! its planned documents with the edition's tombstones, and when it cannot
  //! be folded at all.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS");

  use vibe_dialect::diagnostic::UNSUPPORTED_TARGET_FORMAT;
  use vibe_dialect::{Diagnostic, LoweredChange, Severity, SourceTree, Space, TextEdit};
  use vibe_specdoc::doc::SpecDoc;

  use super::input::FoldInput;
  use super::plan::{FoldEvaluation, plan_input};
  use super::report::{FOLD_PLAN_PROTOCOL, FoldPlan};
  use crate::change::model::is_tombstone;
  use crate::change::{
      CurrentDocument, DialectChange, DialectChanges, DialectSourceRead, DocumentForm, DocumentSet,
      Freshness,
  };

  /// The planned fold of one open dialect change.
  #[derive(Debug, Clone)]
  pub struct DialectFold {
      /// The plan, the planned documents and the planned digests of the touched units.
      pub evaluation: FoldEvaluation,
      /// The name of the change's directory below `changes/archive/`.
      pub archive: String,
      /// True when the change cannot be folded at all; the plan then lists no operation.
      pub stopped: bool,
      /// The text edits of the patch backend (POLY-WRITEBACK-APPLY-3); empty until then.
      pub edits: Vec<TextEdit>,
      /// The source tree after the edits, when they passed every check in memory.
      pub edited: Option<SourceTree>,
  }

  /// The archive name of a change: the name itself when it starts with a
  /// `YYYY-MM-DD-` date, otherwise `<today>-<name>` (PROP-082 ARCHIVE-MOVE).
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-MOVE")]
  pub fn archive_name(name: &str, today: &str) -> String {
      let dated = name.get(..11).is_some_and(|prefix| {
          prefix.char_indices().all(|(index, c)| match index {
              4 | 7 | 10 => c == '-',
              _ => c.is_ascii_digit(),
          })
      });
      if dated {
          name.to_string()
      } else {
          format!("{today}-{name}")
      }
  }

  /// Plan the fold of the open dialect change that `resolve` named in `read`;
  /// `None` only when `change` was not read with `read` (no row of it has
  /// the change's mount).
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS")]
  pub fn plan_dialect_fold(
      read: &DialectChanges,
      change: &DialectChange,
      allow_unpinned: bool,
      today: &str,
  ) -> Option<DialectFold> {
      let source = read.source_of(change)?;
      let archive = archive_name(&change.id, today);
      let errors: Vec<Diagnostic> = change
          .diagnostics
          .iter()
          .filter(|diagnostic| diagnostic.severity == Severity::Error)
          .cloned()
          .collect();
      if !errors.is_empty() {
          return Some(stopped(change, archive, errors));
      }
      if vibe_dialect::patch_backend(&change.dialect, &change.edition).is_none() {
          let reason = Diagnostic {
              severity: Severity::Error,
              code: UNSUPPORTED_TARGET_FORMAT,
              message: format!(
                  "the dialect edition `{}/{}` has no patch backend, so its changes are not folded",
                  change.dialect, change.edition
              ),
              file: Some(change.directory.clone()),
              start_line: None,
              end_line: None,
              address: None,
              fix: None,
          };
          return Some(stopped(change, archive, vec![reason]));
      }
      let docs = with_skeletons(read, change, source);
      let closed = closed_changes(change, source, &archive);
      let prefix = format!("{}/", change.mount);
      let finish = |key: &str, doc: &mut SpecDoc| {
          if let Some(capability) = key.strip_prefix(&prefix) {
              strip_tombstones(doc);
              let fates = vibe_dialect::openspec::archive::fates(capability, &closed);
              vibe_dialect::openspec::archive::add_tombstones(doc, &fates);
          }
      };
      let input = FoldInput {
          finish: Some(&finish),
          ..FoldInput::dialect(change)
      };
      let evaluation = plan_input(input, &docs, allow_unpinned);
      Some(DialectFold {
          evaluation,
          archive,
          stopped: false,
          edits: Vec::new(),
          edited: None,
      })
  }

  fn stopped(change: &DialectChange, archive: String, diagnostics: Vec<Diagnostic>) -> DialectFold {
      DialectFold {
          evaluation: FoldEvaluation {
              plan: FoldPlan {
                  protocol: FOLD_PLAN_PROTOCOL,
                  change: change.id.clone(),
                  freshness: Freshness::Unknown,
                  operations: Vec::new(),
                  would_drop: Vec::new(),
                  diagnostics,
              },
              documents: Default::default(),
              touched: Vec::new(),
          },
          archive,
          stopped: true,
          edits: Vec::new(),
          edited: None,
      }
  }

  /// The node path of `file`, a path below the declared directory `directory`.
  pub(super) fn node_path(directory: &str, file: &str) -> String {
      if directory == "." {
          file.to_string()
      } else {
          format!("{directory}/{file}")
      }
  }

  /// The current documents with a skeleton for every capability that a delta
  /// spec names and that has no capability spec (PROP-082 FOLD-CURRENT-DOCUMENTS).
  fn with_skeletons(read: &DialectChanges, change: &DialectChange, source: &DialectSourceRead) -> DocumentSet {
      let mut docs = read.documents.clone();
      for operation in &change.lowered.operations {
          let key = format!("{}/{}", change.mount, operation.document);
          if docs.documents.contains_key(&key) {
              continue;
          }
          let text = vibe_dialect::openspec::patch::new_capability_text(&source.tree, &change.id, &operation.document);
          let file = format!("specs/{}/spec.md", operation.document);
          let Some(lexed) = vibe_dialect::openspec::lex::lex(text.as_bytes()) else {
              continue;
          };
          let (spec, _) = vibe_dialect::openspec::baseline::lower_capability_spec(&lexed, &file, &operation.document);
          docs.documents.insert(
              key.clone(),
              CurrentDocument {
                  document: key,
                  path: node_path(&source.directory, &file),
                  form: DocumentForm::Markdown,
                  bytes: text.into_bytes(),
                  doc: spec.doc,
              },
          );
      }
      docs
  }

  /// Every closed change of the row, and this change as the archive will hold
  /// it once the fold moved it there (PROP-082 TOMBSTONES-FROM-ARCHIVE).
  fn closed_changes(change: &DialectChange, source: &DialectSourceRead, archive: &str) -> Vec<LoweredChange> {
      let mut closed: Vec<LoweredChange> = source
          .lowered
          .changes
          .iter()
          .filter(|lowered| lowered.space == Space::Closed)
          .cloned()
          .collect();
      let mut archived = change.lowered.clone();
      archived.space = Space::Closed;
      archived.name = archive.to_string();
      closed.push(archived);
      closed
  }

  /// Remove the tombstones among the top-level sections and the direct children of `Requirements`.
  fn strip_tombstones(doc: &mut SpecDoc) {
      for section in &mut doc.sections {
          if section.id.as_deref() == Some("Requirements") {
              section.sections.retain(|child| !is_tombstone(child));
          }
      }
      doc.sections.retain(|section| !is_tombstone(section));
  }
  ```
  (`is_tombstone` is the crate-private helper of `model/documents.rs`; reach it by the path the existing fold modules use if it differs from `crate::change::model::is_tombstone`. This file takes no digest: the plan returns them final, through `finish`.)
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code; the new file starts with `specmark::scope!`; no item enters `lib.rs`. File budget 600: `dialect.rs` ends near 200 lines (`wc -l`). clippy `-D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `fold/dialect.rs` and the re-exports; add `#[cfg(test)]` and `mod fold_dialect_cases;` to `change/mod.rs`.
2. Create `crates/vibe-requirements/src/change/fold_dialect_cases.rs` with `use super::*;`, `use std::fs;`, `use std::path::Path;`, `use vibe_dialect::Severity;`, `use vibe_specdoc::doc::Section;`, the constant `SESSION` with exactly the bytes of `SESSION` in `crates/vibe-requirements/src/change/dialect_pin_cases.rs` (POLY-WRITEBACK-PINS-2), and:
   ```rust
   const MANIFEST: &str = concat!(
       "[project]\n", "group = \"org.acme\"\n", "name = \"auth\"\n", "version = \"1.0.0\"\n", "\n",
       "[[project.sources]]\n", "directory = \"openspec\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"openspec\"\n", "edition = \"2.2\"\n", "mount = \"openspec\"\n", "\n",
       "[[project.sources]]\n", "directory = \".\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"speckit\"\n", "edition = \"1.4\"\n", "mount = \"speckit\"\n",
   );
   const RENAME: &str = "## RENAMED Requirements\n\n- FROM: `### Requirement: Idle timeout`\n- TO: `### Requirement: Session timeout`\n";
   const LEGACY: &str = "## REMOVED Requirements\n\n### Requirement: Old grace\n**Reason**: Gone.\n";
   const NOTIFY: &str = concat!(
       "## Purpose\n", "\n",
       "Notifications tell a user about activity on the account, once a day at most.\n", "\n",
       "## ADDED Requirements\n", "\n", "### Requirement: Daily digest\n",
       "The system SHALL send one digest per day.\n", "#### Scenario: Activity happened\n",
       "- a digest is sent\n",
   );
   const TODAY: &str = "2026-11-30";

   fn write(root: &Path, path: &str, text: &str) {
       let file = root.join(path);
       fs::create_dir_all(file.parent().unwrap()).unwrap();
       fs::write(file, text).unwrap();
   }

   fn read(files: &[(&str, &str)]) -> DialectChanges {
       let root = tempfile::tempdir().unwrap();
       write(root.path(), "vibe.toml", MANIFEST);
       write(root.path(), "openspec/specs/session/spec.md", SESSION);
       for (path, text) in files {
           write(root.path(), path, text);
       }
       read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap()).unwrap()
   }

   fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
       sections.iter().find_map(|section| {
           if section.id.as_deref() == Some(id) { Some(section) } else { find(&section.sections, id) }
       })
   }

   fn plan(read: &DialectChanges, id: &str, allow_unpinned: bool) -> Option<DialectFold> {
       let Ok(Named::Dialect(change)) = resolve(read, id) else {
           panic!("{id} names no dialect change");
       };
       plan_dialect_fold(read, change, allow_unpinned, TODAY)
   }
   ```
3. Test `a_change_that_cannot_be_folded_stops` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-ERRORS-STOP-THE-FOLD")]`: `let read = read(&[("openspec/changes/broken/specs/spec.md", "## ADDED Requirements\n"), ("specs/007-remember-me/spec.md", "# Feature Specification: Remember me\n")]);`. `plan(&read, "openspec:broken", false).unwrap()` is `stopped`, its plan has no operation, `freshness == Freshness::Unknown`, `change == "broken"`, and exactly one diagnostic with `(severity, code, file)` equal to `(Severity::Error, "unsupported-construct", Some("openspec/changes/broken/specs/spec.md"))`. `plan(&read, "speckit:007-remember-me", false).unwrap()` is `stopped` with exactly one diagnostic whose `code == "unsupported-target-format"`, `file == Some("specs/007-remember-me".into())` and `message == "the dialect edition `speckit/1.4` has no patch backend, so its changes are not folded"`. `resolve(&read, "openspec:missing")` matches `Err(ModelError::NoChange { .. })`, and with `let Ok(Named::Dialect(change)) = resolve(&read, "openspec:broken") else { panic!("openspec:broken names no dialect change") };`, `plan_dialect_fold(&DialectChanges::default(), change, false, TODAY)` is `None`.
4. Test `a_new_capability_is_planned_on_its_skeleton` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CURRENT-DOCUMENTS")]`: `let read = read(&[("openspec/changes/add-notifications/specs/notifications/spec.md", NOTIFY)]); let fold = plan(&read, "openspec:add-notifications", true).unwrap();` gives `!fold.stopped`, `fold.archive == "2026-11-30-add-notifications"`, one row with `id == "op-add-57f7875bfb0d"`, `outcome == OperationOutcome::Apply` and `code == None` (without the skeleton its parent `#Requirements` would be missing), a section `Daily_digest` in `fold.evaluation.documents["openspec/notifications"]`, and `read.documents.get("openspec/notifications").is_none()` (the skeleton never enters the read). `archive_name("2026-01-02-shorten", TODAY) == "2026-01-02-shorten"` and `archive_name("2026-1-02-x", TODAY) == "2026-11-30-2026-1-02-x"`.
5. Test `planned_tombstones_are_those_of_the_archive` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS")]`: `let read = read(&[("openspec/changes/archive/2026-01-01-legacy/specs/session/spec.md", LEGACY), ("openspec/changes/rename-idle-timeout/specs/session/spec.md", RENAME)]); let fold = plan(&read, "openspec:rename-idle-timeout", true).unwrap();`. In `fold.evaluation.documents["openspec/session"]` the child ids of `Requirements` are exactly `["Session_timeout", "Idle_timeout", "Old_grace"]` and the section `Idle_timeout` has `status.unwrap().r#ref == Some("#Session_timeout".into())`. Then build the tree the recipe sees after the fold: clone `read.sources[0].tree`, give `specs/session/spec.md` the bytes of `SESSION.replace("### Requirement: Idle timeout", "### Requirement: Session timeout")`, replace `changes/rename-idle-timeout/` by `changes/archive/2026-11-30-rename-idle-timeout/` in every path, sort the files by path, and lower it with `vibe_dialect::recipe("openspec", "2.2").unwrap()`; with `expected` the `unit_digest` of the section `Idle_timeout` of its document `session`, the `TouchedUnit` with `id == "Idle_timeout"` has `digest == expected` and the row `op-rename-617b4267f15a` has `planned == Some(expected)`.
6. Run the check (3 passed), then `cargo test -p vibe-requirements --lib change::`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** The patch backend and the in-memory checks (POLY-WRITEBACK-APPLY-3), any write (POLY-WRITEBACK-APPLY-5), the command (POLY-WRITEBACK-APPLY-6), completing `#<id>` refs into full addresses, and a skeleton for any edition but `openspec/2.2`.

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `fold/mod.rs` or `fold/dialect.rs` run one after another.
