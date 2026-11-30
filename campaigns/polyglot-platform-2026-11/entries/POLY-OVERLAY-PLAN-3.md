# POLY-OVERLAY-PLAN-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `plan_fold` applies the operations that pass every check to an in-memory copy of their documents — `add`, `replace`, `retext`, `remove` (tombstones in place), `rename` (tombstone after the unit), `move` — fills each row's `planned` digest and the list of touched units, and the result documents written with `vibe_specdoc::to_xml` equal fixed expected bytes.

**Write.** `crates/vibe-requirements/src/change/fold/mod.rs`, `crates/vibe-requirements/src/change/fold/plan.rs`, `crates/vibe-requirements/src/change/fold/effect.rs`, `crates/vibe-requirements/src/change/fold_effect_cases.rs`, `crates/vibe-requirements/src/change/mod.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::fold_effect_cases`

**Depends on.** POLY-OVERLAY-PLAN-2, POLY-MODEL-RELATES

**Read first.**
- `crates/vibe-requirements/src/change/fold/plan.rs` (from POLY-OVERLAY-PLAN-1/2: `plan_fold`, `FoldEvaluation { plan, documents, touched }`, `TouchedUnit`, `fold_order`)
- `crates/vibe-requirements/src/change/freshness.rs` (from POLY-OVERLAY-PINS-1: `replaced`, `retexted`)
- `crates/vibe-requirements/src/change/model/documents.rs` (from POLY-OVERLAY-MODEL-2: `DocumentSet`, `split_address`, `is_tombstone`, `find_section`)
- `crates/vibe-requirements/src/change/fold_plan_cases.rs` (the `plan` helper, `REMEMBER_ME`) and `freshness_cases.rs` (`REPLACE_15`, `ADD_LOGOUT`)
- `crates/vibe-specdoc/src/doc.rs` (`SpecDoc`, `Section`, `StatusEl`; `Section` has `kind`, `key`, `label` once capability POLY-MODEL-ATTRS is done and `relations: Vec<Relation>` once capability POLY-MODEL-RELATES is done)
- `crates/vibe-specdoc/src/xml_out.rs` (fn `section` and `status_attrs`: a section writes `title`, `kind`, `key`, `label`; a status writes `stage`, `state`, `comment`, `ref`, in those orders)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (facts OPERATION-ADD, OPERATION-RETEXT, OPERATION-REMOVE, OPERATION-RENAME, OPERATION-MOVE, FOLD-PLAN-REPORT member `planned`, FOLD-POST-VERIFY list of touched units)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-ADD, #OPERATION-RETEXT, #OPERATION-REMOVE, #OPERATION-MOVE, #OPERATION-RENAME (all under spec://org.vibevm.core/vibevm/common/PROP-080). Status: OPERATION-ADD, OPERATION-RETEXT, OPERATION-REMOVE and OPERATION-MOVE become impl/done in this entry. OPERATION-RENAME stays spec/done (its dialect half belongs to POLY-WRITEBACK); OPERATION-REPLACE becomes impl/done with child accounting in POLY-OVERLAY-PLAN-4.

**Decisions already made.**
- New child module `fold/effect.rs` (declared `mod effect;` in `fold/mod.rs`). Line 2: `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-CLASSES");`. Items, all `pub(super)`: `struct Working { pub(super) documents: BTreeMap<String, SpecDoc>, renamed: BTreeMap<(String, String), String> }` (documents cloned from the `DocumentSet`, keyed by document path; `renamed` maps (document, old id) to the new id of each rename applied so far); `fn from_set(docs: &DocumentSet) -> Working`; `#[derive(Debug, Clone, Copy, PartialEq, Eq)] enum EffectError { TargetMissing, ParentMissing }`; `fn apply(&mut self, op: &Operation, payload: Option<&Section>) -> Result<(), EffectError>`.
- Addresses are resolved with `split_address`; when (document, id) is in `renamed` the new id is used, because a target and a parent always name the documents as they were before the fold. A target that is not a live unit, or a missing payload for `add`/`replace`/`retext`, gives `TargetMissing`; a parent id that is not a live unit gives `ParentMissing`.
- Effects (build sections with `Section::default()` plus field assignment, or by cloning; never a `Section { .. }` literal):
  - `add`: push a clone of the payload section as the last child of the parent section, or as the last top-level section for a document address.
  - `replace`: the target becomes `freshness::replaced(target, payload)`; `retext`: `freshness::retexted(target, payload)`.
  - `remove`: the target keeps `id`, `title`, `key` and its child sections; `blocks` cleared, `kind = None`, `label = None`, `relations` cleared, `status = Some(void)` with `comment = op.reason.clone()`, `r#ref = op.heir.clone()`. Each section inside it, at any depth: a tombstone stays unchanged with its whole subtree; any other section gets `blocks` cleared, `kind = None`, `label = None`, `relations` cleared, `status = Some(void)` with no comment and no ref when it has an id and `status = None` when it has none, and its children are processed the same way.
  - `rename`: the unit gets `id = Some(to_key)` and, when it has a key, `key = Some(to_key)`; title, blocks, relations and children stay. Directly after it in the same sibling list a tombstone is inserted: old `id`, old `title`, old `key`, `status = Some(void)` with `r#ref = Some(<target up to and including # followed by to_key>)` and no comment, nothing else. Record the rename in `renamed`.
  - `move`: take the unit out of its sibling list and push it as the last child of the parent section, or as the last top-level section for a document address.
  - `void` is `StatusEl { stage: progress_core::model::Stage::Spec, state: progress_core::model::State::Void, action: None, actionstage: None, audience: Vec::new(), comment, r#ref }`.
  - Mutable lookup through a private `fn locate(sections: &[Section], id: &str) -> Option<Vec<usize>>` (index path, depth-first, document order) and `get_mut` walks; no indexing that can panic.
- In `plan.rs`, after the checks: `let mut working = effect::Working::from_set(docs);` and, for each operation in fold order whose outcome is `Apply`, `working.apply(op, model.payload_of(&op.id).map(|p| &p.section))`; an `Err` turns that operation into `Refused` with the `vibe_dialect` constant `TARGET_MISSING` (already imported in `plan.rs`) and its `target-missing` error diagnostic from `wording` (it cannot happen after step 5, but it is never silent). Then `FoldEvaluation.documents` holds the working documents that at least one `Apply` operation touched.
- `planned`: for `Apply` and `AlreadyApplied` rows, `unit_digest` of the section with the target id in the result document (the working document when there is one, otherwise the current one), or `None` when no section has that id; `None` for `Refused`. For a `rename` this is the tombstone, as PROP-080 defines.
- `touched` (one `TouchedUnit` per unit FOLD-POST-VERIFY names), for `Apply` operations in fold order: `add`, `replace`, `retext`, `move` — the target id; `remove` — the target id (the tombstone); `rename` — the new id, then the old id. Each with `document` and the `unit_digest` in the result document.
- No `unwrap`/`expect` in production code. `effect.rs` and the test file stay under 600 lines; `plan.rs` grows by under 50 lines and must stay under 600 (`wc -l`). clippy `-D warnings`.

**Tests and steps.**
1. Create `effect.rs`, wire it into `plan.rs` as decided.
2. Create `fold_effect_cases.rs` (declared `#[cfg(test)] mod fold_effect_cases;` in `change/mod.rs`) with `use super::*;`, `use super::documents_cases::{ADDR, SESSION, load, project};`, `use super::freshness_cases::{ADD_LOGOUT, REPLACE_15};`, and a helper `fn evaluate(delta: &str, payloads: &[(&str, &str)]) -> FoldEvaluation` (`project(delta, payloads, SESSION)`, `load`, `plan_fold(&model, &docs, true)`), and `fn written(e: &FoldEvaluation) -> String` = `vibe_specdoc::to_xml(&e.documents["common/SESSION"])`. `REMEMBER_ME` is `ADD_LOGOUT.replace("LOGOUT", "REMEMBER-ME").replace("Logout", "Remember me")`. Every address is `ADDR` + `#` + id.
3. Test `remove_turns_the_unit_and_its_children_into_tombstones` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-REMOVE")]`: delta `"schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT\"\nreason = \"Superseded.\"\nheir = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\n"`. `written` equals `SESSION` with its nine lines from `    <IDLE-TIMEOUT title=` through `    </IDLE-TIMEOUT>` replaced by exactly:
```
    <IDLE-TIMEOUT title="Idle timeout" key="Idle timeout">
      <status stage="spec" state="void" comment="Superseded." ref="spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"/>
      <ACTIVE-SESSION-IS-KEPT title="Active session is kept" key="Active session is kept">
        <status stage="spec" state="void"/>
      </ACTIVE-SESSION-IS-KEPT>
      <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" key="Session ends when idle">
        <status stage="spec" state="void"/>
      </SESSION-ENDS-WHEN-IDLE>
    </IDLE-TIMEOUT>
```
   and `touched == [TouchedUnit { document: "common/SESSION".into(), id: "IDLE-TIMEOUT".into(), digest: <unit_digest of IDLE-TIMEOUT in e.documents> }]`, equal to the row's `planned`.
4. Test `rename_inserts_a_tombstone_and_maps_later_addresses` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME")]`: a delta renaming `#LOGOUT` with `to_key = "EXPLICIT-LOGOUT"` gives `written` equal to `SESSION` with its three `LOGOUT` lines replaced by exactly:
```
    <EXPLICIT-LOGOUT title="Logout" kind="req" key="EXPLICIT-LOGOUT">
      <p>The system SHALL end a session on request.</p>
    </EXPLICIT-LOGOUT>
    <LOGOUT title="Logout" key="Logout">
      <status stage="spec" state="void" ref="spec://org.fixture/alpha/common/SESSION#EXPLICIT-LOGOUT"/>
    </LOGOUT>
```
   with `touched` ids `["EXPLICIT-LOGOUT", "LOGOUT"]`. A second delta — op-1 rename `#REQUIREMENTS` to_key `RULES`, op-2 add `#REMEMBER-ME` with parent `#REQUIREMENTS` and payload `REMEMBER_ME` — gives a result (read back with `vibe_specdoc::from_xml(&written(&e))`) whose top level is `RULES` then the tombstone `REQUIREMENTS`, and whose `RULES` has `REMEMBER-ME` as its last child.
5. Test `add_move_replace_and_retext_give_the_expected_document` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-ADD")]`: op-1 replace `#IDLE-TIMEOUT` (payload `op-1.xml` = `REPLACE_15`); op-2 retext `#LOGOUT` (payload `op-2.xml` = `"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <LOGOUT title=\"Ignored\" kind=\"principle\" key=\"Other\">\n    <p>The system SHALL end a session on every request.</p>\n  </LOGOUT>\n</spec>\n"`); op-3 move `#LEGACY-GRACE` with `parent = "spec://org.fixture/alpha/common/SESSION"`; op-4 add `#REMEMBER-ME` with parent `#REQUIREMENTS` (payload `op-4.xml` = `REMEMBER_ME`). Every row is `Apply` and `written` equals exactly:
```
<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Session</title>
  <REQUIREMENTS title="Requirements">
    <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
      <p>The system SHALL end a session after 15 minutes without activity.</p>
      <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
        <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>
      </ACTIVE-SESSION-IS-KEPT>
      <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
        <p>WHEN no request arrives for 15 minutes THEN the session ends.</p>
      </SESSION-ENDS-WHEN-IDLE>
    </IDLE-TIMEOUT>
    <LOGOUT title="Logout" kind="req" key="Logout">
      <p>The system SHALL end a session on every request.</p>
    </LOGOUT>
    <REMEMBER-ME title="Remember me" kind="req" key="Remember me">
      <p>The system SHALL end a session on request.</p>
    </REMEMBER-ME>
  </REQUIREMENTS>
  <LEGACY-GRACE title="Legacy grace" kind="req" key="Legacy grace">
    <p>The system SHALL keep a grace period of 5 minutes.</p>
  </LEGACY-GRACE>
</spec>
```
   The op-1 row's `planned` equals `unit_digest` of the `IDLE-TIMEOUT` section of `vibe_specdoc::from_xml(REPLACE_15)`.
6. In `PROP-080-overlay-operations-and-fold.xml` replace `<OPERATION-ADD fact="true" status="spec/done">`, `<OPERATION-RETEXT fact="true" status="spec/done">`, `<OPERATION-REMOVE fact="true" status="spec/done">` and `<OPERATION-MOVE fact="true" status="spec/done">` with the same text ending in `status="impl/done">`. Run the check, then `cargo test -p vibe-requirements --lib change::fold_` (all fold test modules stay green), `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** Child accounting and unit rules (POLY-OVERLAY-PLAN-4), writing files (POLY-OVERLAY-APPLY-1), dialect renames, and moves across documents.

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `fold/mod.rs`, `fold/plan.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
