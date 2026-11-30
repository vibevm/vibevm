# POLY-WRITEBACK-APPLY-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::plan_input(FoldInput::dialect(change), docs, allow_unpinned)` plans a dialect change with the native fold rules under the title policy: a rename to `Session timeout` gets the id `Session_timeout`, that title and key and the scenario ids `Session_timeout-s-Active_session_is_kept` and `Session_timeout-s-Session_ends_when_idle`, a new name `encode_title` refuses is `invalid-key`, a taken one `target-exists`, and an add of the renamed address `conflicting-operations`, while `plan_fold` of a native change keeps every result it had; a `finish` hook of the input runs on the planned documents before the plan takes the digests it returns.

**Write.** `crates/vibe-requirements/src/change/fold/input.rs` (new), `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold/conflicts.rs`, `crates/vibe-requirements/src/change/fold/effect.rs`, `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/fold_title_cases.rs` (new), `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::fold_title_cases`

**Depends on.** POLY-LINK-CHANGES, POLY-OVERLAY-PLAN, POLY-NAMES-CODEC

**Read first.**
- `crates/vibe-requirements/src/change/fold/plan.rs` (exists once POLY-OVERLAY-PLAN is done): `plan_fold(model, docs, allow_unpinned) -> FoldEvaluation` and every place its body reads `model` (the id, the operations, `model.payload_of`, `operation_states(model, docs)`, `freshness::already_applied(op, model, docs)`); step 5 for a `rename` (the grammar test of `to_key` that gives `INVALID_KEY`, the new address that gives `TARGET_EXISTS` and `renamed_to`); step 6 (the `invariants::reads_back(now, form)` call); the calls `conflicts::conflicting(..)` and `working.apply(..)`.
- `crates/vibe-requirements/src/change/fold/conflicts.rs` (POLY-OVERLAY-PLAN-2): `conflicting(operations, docs)` and contradiction 2, the new address of a rename.
- `crates/vibe-requirements/src/change/fold/effect.rs` (POLY-OVERLAY-PLAN-3): `Working::apply(&mut self, op, payload) -> Result<(), EffectError>`, its `rename` branch and the `renamed` map.
- `crates/vibe-requirements/src/change/freshness.rs` (POLY-LINK-CHANGES-1): `pub(crate) fn state_of(op, payload, docs, new_id) -> OperationState` and `pub(crate) fn already_applied_to(op, payload, docs, new_id) -> bool`.
- `crates/vibe-requirements/src/change/model/dialect.rs` (POLY-LINK-CHANGES-1): `read_dialect_changes`, `DialectChanges { changes, documents, .. }`, `DialectChange { id, operations, payload, .. }`; and its test fixture `crates/vibe-requirements/src/change/dialect_change_cases.rs`: `pub(super) const MANIFEST`, `pub(super) const SESSION`.
- `crates/vibe-requirements/src/change/model.rs` and `model/documents.rs`: `ChangeModel { id, operations, payload, .. }`, `PayloadUnit { operation, path, bytes, section }`, `DocumentForm`, `DocumentSet`.
- `crates/vibe-specdoc/src/names.rs` (POLY-NAMES-CODEC): `encode_title(key) -> Result<String, NameError>`, `child_id(parent_id, child_key) -> Result<String, NameError>`.
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`: OPERATION-RENAME, FOLD-TARGET-STATE, FOLD-CONFLICTS, FOLD-UNIT-RULES; PROP-082 FOLD-PLANNED-DOCUMENTS (the rename rule).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME` (its dialect sentence: the new id, the new title and the ids of child units follow the edition), and in part `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-TARGET-STATE` ("the identity policy of the unit") and `spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS` (the rename rule; the tombstones are POLY-WRITEBACK-APPLY-2). Status: OPERATION-RENAME becomes impl/done in this entry (step 5); its native half is POLY-OVERLAY-PLAN-3.

**Decisions already made.**
- The check before and after the work: no test module `fold_title_cases` exists today, so the filter matches nothing and the wrapper exits 1. After the work three tests run and pass.
- One fold for both storage forms (PROP-080 CHANGE-MODEL): a dialect change is a `DialectChange`, not a `ChangeModel` (POLY-LINK-CHANGES-1), so the fold reads a borrowed view of either. New file `crates/vibe-requirements/src/change/fold/input.rs`, declared `mod input;` in `fold/mod.rs`, exactly:
  ```rust
  //! What a fold reads of a change, whatever its storage form (PROP-080
  //! CHANGE-MODEL), and the identity policy of the units it targets (PROP-079).

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME");

  use vibe_core::manifest::change::Operation;
  use vibe_specdoc::doc::SpecDoc;

  use crate::change::{ChangeModel, DialectChange, PayloadUnit};

  /// The identity policy of the units a change targets: `Identity` for native
  /// documents, `Title` for the lowered documents of a dialect.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum IdentityPolicy {
      /// The new id of a rename is `to_key`, which must match `[A-Za-z][A-Za-z0-9_-]*`.
      Identity,
      /// The new id of a rename is `encode_title(to_key)`; its children take `child_id(new id, key)`.
      Title,
  }

  impl IdentityPolicy {
      /// The id a rename to `to_key` gives, or `None` when `to_key` gives no valid id.
      #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME")]
      pub fn renamed_id(self, to_key: &str) -> Option<String> {
          match self {
              IdentityPolicy::Identity => is_identity(to_key).then(|| to_key.to_string()),
              IdentityPolicy::Title => vibe_specdoc::names::encode_title(to_key).ok(),
          }
      }
  }

  /// `[A-Za-z][A-Za-z0-9_-]*`.
  fn is_identity(id: &str) -> bool {
      let mut chars = id.chars();
      chars.next().is_some_and(|first| first.is_ascii_alphabetic())
          && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
  }

  /// What a fold reads of one change: its id, its operations, the units they
  /// bring, the identity policy of their targets, and an optional last touch
  /// of the planned documents.
  #[derive(Clone, Copy)]
  pub struct FoldInput<'a> {
      pub id: &'a str,
      pub operations: &'a [Operation],
      pub payload: &'a [PayloadUnit],
      pub policy: IdentityPolicy,
      /// Runs once on every planned document that an operation names, with its
      /// key, after the operations are applied and before any planned digest
      /// is taken; `None` for a native change. A dialect fold puts the
      /// tombstones of its edition in place with it (POLY-WRITEBACK-APPLY-2),
      /// so the digests the plan returns are final.
      pub finish: Option<&'a dyn Fn(&str, &mut SpecDoc)>,
  }

  impl<'a> FoldInput<'a> {
      /// A native change: its units follow the identity policy.
      pub fn native(model: &'a ChangeModel) -> Self {
          FoldInput {
              id: &model.id,
              operations: &model.operations,
              payload: &model.payload,
              policy: IdentityPolicy::Identity,
              finish: None,
          }
      }

      /// A dialect change: every edition of this campaign uses the title
      /// policy; the fold of the edition sets `finish`.
      pub fn dialect(change: &'a DialectChange) -> Self {
          FoldInput {
              id: &change.id,
              operations: &change.operations,
              payload: &change.payload,
              policy: IdentityPolicy::Title,
              finish: None,
          }
      }

      /// The unit an operation brings.
      pub fn payload_of(&self, operation: &str) -> Option<&'a PayloadUnit> {
          self.payload.iter().find(|unit| unit.operation == operation)
      }

      /// The new id of a rename, by the policy; `None` for every other class.
      pub fn new_id(&self, operation: &Operation) -> Option<String> {
          operation
              .to_key
              .as_deref()
              .and_then(|key| self.policy.renamed_id(key))
      }
  }
  ```
  (`FoldInput` derives no `Debug`, because a `dyn Fn` has none; nothing prints it.) `fold/mod.rs` adds `pub use input::{FoldInput, IdentityPolicy};` and adds `plan_input` to its `pub use plan::{..};` line; `change/mod.rs` adds `FoldInput, IdentityPolicy, plan_input` to its `pub use fold::{..};` line.
- `fold/plan.rs`: the body of `plan_fold` moves into the new `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS")] pub fn plan_input(input: FoldInput<'_>, docs: &DocumentSet, allow_unpinned: bool) -> FoldEvaluation`, and `plan_fold` keeps its signature, doc and edge with the body `plan_input(FoldInput::native(model), docs, allow_unpinned)`. In the moved body, with `let payload = |op: &Operation| input.payload_of(&op.id).map(|unit| &unit.section);`:
  1. the change id is `input.id`, the operations are `input.operations`, and every `model.payload_of(&op.id)` becomes `input.payload_of(&op.id)`;
  2. the states become `input.operations.iter().map(|op| state_of(op, payload(op), docs, input.new_id(op).as_deref())).collect::<Vec<_>>()` instead of `operation_states(model, docs)`, and step 4 calls `already_applied_to(op, payload(op), docs, input.new_id(op).as_deref())` instead of `freshness::already_applied(op, model, docs)` (import both from `crate::change::freshness`);
  3. step 5 for a `rename`: `input.new_id(op)` being `None` gives `INVALID_KEY` (this replaces the grammar test of `to_key`; remove that private test when nothing else uses it); the new address is the target up to and including `#` followed by that new id, for `TARGET_EXISTS` and for `renamed_to`;
  4. step 3 calls `conflicts::conflicting(input.operations, docs, input.policy)`;
  5. the effect loop calls `working.apply(op, payload(op), input.policy)`;
  6. step 6 reads a result back in `DocumentForm::Xml` when `input.policy` is `IdentityPolicy::Title` (a lowered document is in the normal form of the XML reader, PROP-081 LOWERED-DOCUMENT-ROUND-TRIP), and in the `form` of the current document otherwise, as before;
  7. when `input.finish` is `Some(finish)`: directly after the loop that applies the `apply` operations, and before any `planned` digest or touched-unit digest is taken, `finish(key, doc)` runs once on every working document (`working.documents`) whose key is the document of an operation's target (`split_address(&op.target)`), whether or not an operation on it was applied; the `planned` digest of every `apply` and `already-applied` row and the digest of every touched unit are then taken from `working.documents`, so they hold what `finish` made. With `finish` set to `None` nothing of this runs and every digest is the one of today (a working document starts as a clone of the current document).
  Every other rule of the fold stays as it is; for a native change every row, code and diagnostic is unchanged (all `change::fold_` modules stay green).
- `fold/conflicts.rs`: `conflicting` gains the parameter `policy: IdentityPolicy` (import `super::input::IdentityPolicy`); in contradiction 2 the new address of a rename is its target up to and including `#` followed by `policy.renamed_id(to_key)`, and a rename without a new id takes part in no contradiction 2.
- `fold/effect.rs`: `Working::apply` gains the parameter `policy: IdentityPolicy`. In the `rename` branch the new id is `op.to_key.as_deref().and_then(|key| policy.renamed_id(key))`; `None` gives `EffectError::TargetMissing` (step 5 refused such a rename already). Under `IdentityPolicy::Identity` the effect stays exactly as it is. Under `IdentityPolicy::Title` the unit gets `id = Some(new_id)`, `title = to_key`, `key = Some(to_key)`, and every direct child section `c` that has `key: Some(k)` gets `c.id = Some(child_id(&new_id, k))` when `vibe_specdoc::names::child_id` gives `Ok` (and keeps its id otherwise); blocks, relations and the contents of the children stay. The tombstone after the unit, the `renamed` map and the touched units are built as for a native rename (old id, old title, old key, `ref` the new address); POLY-WRITEBACK-APPLY-2 replaces the tombstones of a dialect document by the edition's own.
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code; the new file starts with `specmark::scope!`; no item enters `lib.rs`. File budget 600: `input.rs` ends near 100 lines; `plan.rs` must stay under 600 (`wc -l` before and after; it changes by about 10 lines here); `effect.rs` grows by about 20. clippy `-D warnings` (the removed grammar test must leave no dead code). `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `fold/input.rs`; move the body of `plan_fold` into `plan_input` with the seven changes; extend `conflicting` and `Working::apply`; add the re-exports. Run `cargo test -p vibe-requirements --lib change::fold_` and see every native fold module stay green.
2. Add `#[cfg(test)]` and `mod fold_title_cases;` to `change/mod.rs` and create `crates/vibe-requirements/src/change/fold_title_cases.rs` with `use super::*;`, `use std::fs;`, `use std::path::Path;`, `use vibe_core::manifest::change::{BasePin, Operation, OperationClass};`, `use vibe_specdoc::doc::{Section, SpecDoc};`, `use super::dialect_change_cases::{MANIFEST, SESSION};` (the `pub(super)` fixtures of POLY-LINK-CHANGES-1: an OpenSpec row `openspec`, a Spec Kit row `.` that finds nothing here, and the 21-line capability spec; this entry does not depend on POLY-WRITEBACK-PINS-2, so it copies nothing from `dialect_pin_cases.rs`), and:
   ```rust
   const DOC: &str = "spec://org.acme/auth/openspec/session";
   const RENAME: &str = "## RENAMED Requirements\n\n- FROM: `### Requirement: Idle timeout`\n- TO: `### Requirement: Session timeout`\n";

   fn write(root: &Path, path: &str, text: &str) {
       let file = root.join(path);
       fs::create_dir_all(file.parent().unwrap()).unwrap();
       fs::write(file, text).unwrap();
   }

   fn read(files: &[(&str, &str)]) -> DialectChanges {
       let root = tempfile::tempdir().unwrap();
       write(root.path(), "vibe.toml", MANIFEST);
       for (path, text) in files {
           write(root.path(), path, text);
       }
       read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap()).unwrap()
   }

   fn operation(id: &str, class: OperationClass, target: &str) -> Operation {
       Operation {
           id: id.to_string(),
           class,
           target: format!("{DOC}#{target}"),
           parent: None,
           base: BasePin::Unpinned,
           to_key: None,
           reason: None,
           heir: None,
           payload: None,
       }
   }

   fn rename(to_key: &str) -> Operation {
       let mut op = operation("op-rename-1", OperationClass::Rename, "Idle_timeout");
       op.to_key = Some(to_key.to_string());
       op
   }

   fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
       sections.iter().find_map(|section| {
           if section.id.as_deref() == Some(id) { Some(section) } else { find(&section.sections, id) }
       })
   }

   fn row(evaluation: &FoldEvaluation, id: &str) -> (OperationOutcome, Option<&'static str>) {
       let row = evaluation.plan.operations.iter().find(|row| row.id == id).unwrap();
       (row.outcome, row.code)
   }
   ```
3. Test `a_rename_follows_the_title_policy` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME")]`: `let read = read(&[("openspec/specs/session/spec.md", SESSION)]); let ops = [rename("Session timeout")]; let input = FoldInput { id: "rename-it", operations: &ops, payload: &[], policy: IdentityPolicy::Title, finish: None }; let e = plan_input(input, &read.documents, true);` Then `row(&e, "op-rename-1") == (OperationOutcome::Apply, None)`, the row's `renamed_to == Some(format!("{DOC}#Session_timeout"))`, and in `e.documents["openspec/session"]` the section `Session_timeout` has `title == "Session timeout"`, `key == Some("Session timeout".into())` and the child ids `["Session_timeout-s-Active_session_is_kept", "Session_timeout-s-Session_ends_when_idle"]`, and the section `Idle_timeout` exists with `status.is_some()` (its tombstone); the touched ids are `["Session_timeout", "Idle_timeout"]`. With `FoldInput { policy: IdentityPolicy::Identity, ..input }` the row is `(OperationOutcome::Refused, Some("invalid-key"))`. Then the hook: with
   ```rust
   let finish = |_: &str, doc: &mut SpecDoc| {
       for section in &mut doc.sections {
           for child in &mut section.sections {
               if child.id.as_deref() == Some("Idle_timeout")
                   && let Some(status) = &mut child.status
               {
                   status.r#ref = Some("#Session_timeout".to_string());
               }
           }
       }
   };
   let hooked = plan_input(FoldInput { finish: Some(&finish), ..input }, &read.documents, true);
   ```
   the section `Idle_timeout` of `hooked.documents["openspec/session"]` has `status.as_ref().unwrap().r#ref == Some("#Session_timeout".to_string())`; the `planned` of the row `op-rename-1` of `hooked` equals `vibe_specdoc::unit_digest` of that section and differs from the `planned` of the same row of `e`; and the touched unit `Idle_timeout` of `hooked` has that digest too.
4. Test `title_ids_decide_taken_names_and_conflicts` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-TARGET-STATE")]`: on the same `read`: a plan of `[rename(" Session timeout")]` under the title policy gives `(Refused, Some("invalid-key"))` (`encode_title` refuses surrounding whitespace); `[rename("Requirements")]` gives `(Refused, Some("target-exists"))` (the id of the section `Requirements` is taken); and `[rename("Session timeout"), { let mut add = operation("op-add-1", OperationClass::Add, "Session_timeout"); add.parent = Some(format!("{DOC}#Requirements")); add }]` gives `(Refused, Some("conflicting-operations"))` for both `op-rename-1` and `op-add-1`.
5. Test `a_dialect_change_is_planned_as_read` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS")]`: `let read = read(&[("openspec/specs/session/spec.md", SESSION), ("openspec/changes/rename-idle-timeout/specs/session/spec.md", RENAME)]);` with `let change = read.changes.iter().find(|change| change.id == "rename-idle-timeout").unwrap();`, `plan_input(FoldInput::dialect(change), &read.documents, true)` has the row `op-rename-617b4267f15a` with `(OperationOutcome::Apply, None)` and `renamed_to == Some(format!("{DOC}#Session_timeout"))`, and `e.plan.change == "rename-idle-timeout"`. With the capability spec already renamed (`SESSION.replace("### Requirement: Idle timeout", "### Requirement: Session timeout")` in place of `SESSION`) the row is `(OperationOutcome::AlreadyApplied, None)`. Then in `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` replace `<OPERATION-RENAME fact="true" status="spec/done">` with `<OPERATION-RENAME fact="true" status="impl/done">`; change no other byte.
6. Run the check (3 passed), then `cargo test -p vibe-requirements --lib change::`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** The tombstones of a dialect document, the skeleton of a new capability, the patch and any write (POLY-WRITEBACK-APPLY-2 and later), the identity policy of a Spec Kit unit (its features are never folded), and any change to the native rename, its tombstone or its texts.

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `fold/mod.rs`, `fold/plan.rs`, `fold/conflicts.rs`, `fold/effect.rs` or `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` run one after another.
