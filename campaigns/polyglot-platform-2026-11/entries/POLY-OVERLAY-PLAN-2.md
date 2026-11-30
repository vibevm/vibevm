# POLY-OVERLAY-PLAN-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `plan_fold` refuses with `conflicting-operations` every operation that takes part in a contradiction: two operations on one target, an `add` of a rename's new address, a change to or under a unit the same change removes, and a `move` into the moved unit itself.

**Write.** `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold/conflicts.rs`, `crates/vibe-requirements/src/change/fold_conflict_cases.rs`, `crates/vibe-requirements/src/change/mod.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::fold_conflict_cases`

**Depends on.** POLY-OVERLAY-PLAN-1

**Read first.**
- `crates/vibe-requirements/src/change/fold/plan.rs` (from POLY-OVERLAY-PLAN-1: `plan_fold`, the per-operation decision, the step 3 slot, `wording`)
- `crates/vibe-requirements/src/change/model/documents.rs` (`DocumentSet::section`, `split_address`, `find_section`)
- `crates/vibe-requirements/src/change/fold_plan_cases.rs` (from POLY-OVERLAY-PLAN-1: the `plan` helper and `REMEMBER_ME`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (facts FOLD-CONFLICTS, OPERATION-CLASSES)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-CONFLICTS, spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-CLASSES. Status: FOLD-CONFLICTS and OPERATION-CLASSES become impl/done in this entry.

**Decisions already made.**
- New child module `fold/conflicts.rs` (declared `mod conflicts;` in `fold/mod.rs`; it keeps `plan.rs` inside its budget). Line 2: `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-CONFLICTS");`. One function: `pub(super) fn conflicting(operations: &[Operation], docs: &DocumentSet) -> std::collections::BTreeSet<String>` returning the ids of every operation that takes part in a contradiction. It looks only at the documents as they are before the fold.
- The five contradictions (an operation can take part in several; it is refused once):
  1. Two or more operations have the same `target` string: all of them.
  2. An `add` whose `target` equals the new address of a `rename` (the rename's target up to and including `#`, then its `to_key`): the add and the rename.
  3. A `replace`, `retext`, `rename` or `move` whose target lies inside a unit that a `remove` of the same change removes — the removed unit is `docs.section(remove.target)` and "inside" means its id is found by `find_section` among that unit's descendant sections, in the same document: the operation and the remove.
  4. An `add` or a `move` whose `parent` is the target of a `remove` or lies inside the removed unit (same test): the operation and the remove.
  5. A `move` whose `parent` equals its own `target` or lies inside the moved unit: the move.
- In `plan.rs` step 3 marks every id of the set `Refused` with the `vibe_dialect` constant `CONFLICTING_OPERATIONS` (add it to the line `use vibe_dialect::diagnostic::{..};` of `plan.rs`) before step 4 runs. `wording` gains `conflicting-operations` — message `this operation contradicts another operation of the same change`, fix `keep one operation per unit and do not touch a unit the change removes`.
- No `unwrap`/`expect` in production code. `conflicts.rs` and the test file stay under 600 lines; `plan.rs` grows by under 20 lines (`wc -l`). clippy `-D warnings`.

**Tests and steps.**
1. Create `conflicts.rs`, call it from step 3, extend `wording`.
2. Create `fold_conflict_cases.rs` (declared `#[cfg(test)] mod fold_conflict_cases;` in `change/mod.rs`) with the same imports and `plan` helper as `fold_plan_cases.rs`, `allow_unpinned = true` in every test, and `REMEMBER_ME` as there.
3. Test `contradicting_operations_are_refused_together` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-CONFLICTS")]`: op-1 remove `#IDLE-TIMEOUT`; op-2 retext `#ACTIVE-SESSION-IS-KEPT` with payload `op-2.xml` = `"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <ACTIVE-SESSION-IS-KEPT title=\"Active session is kept\">\n    <p>WHEN a request arrives THEN the session stays open.</p>\n  </ACTIVE-SESSION-IS-KEPT>\n</spec>\n"`; op-3 add `#REMEMBER-ME` with parent `#IDLE-TIMEOUT` and payload `REMEMBER_ME`; op-4 rename `#LOGOUT` to_key `EXPLICIT-LOGOUT`; op-5 add `#EXPLICIT-LOGOUT` with parent `#REQUIREMENTS` and payload `ADD_LOGOUT.replace("LOGOUT", "EXPLICIT-LOGOUT")`; op-6 move `#LEGACY-GRACE` with parent `#LEGACY-GRACE`; op-7 remove `#GONE`. Ops 1 to 6 are `(Refused, Some("conflicting-operations"))`, each with one error diagnostic of that code; op-7 is `AlreadyApplied`.
4. Test `two_operations_on_one_target_conflict` (same edge): op-1 remove `#LEGACY-GRACE`, op-2 rename `#LEGACY-GRACE` to_key `GRACE`, op-3 remove `#LOGOUT`: op-1 and op-2 refused with `conflicting-operations`, op-3 is `(Apply, None)`.
5. Test `move_into_its_own_subtree_conflicts` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-CLASSES")]`: op-1 move `#IDLE-TIMEOUT` with parent `#ACTIVE-SESSION-IS-KEPT` is refused with `conflicting-operations`; a second plan with op-1 move `#IDLE-TIMEOUT` with parent `#LEGACY-GRACE` gives `(Apply, None)`. (Every address is `ADDR` + `#` + id.)
6. In `PROP-080-overlay-operations-and-fold.xml` replace `<FOLD-CONFLICTS fact="true" status="spec/done">` and `<OPERATION-CLASSES fact="true" status="spec/done">` with the same text ending in `status="impl/done">`. Run the check, then `cargo test -p vibe-requirements --lib change::fold_plan_cases` (stays green), `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** Applying operations (POLY-OVERLAY-PLAN-3), child accounting and unit rules (POLY-OVERLAY-PLAN-4), and conflicts across two changes (that is what pins are for).

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `fold/mod.rs`, `fold/plan.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
