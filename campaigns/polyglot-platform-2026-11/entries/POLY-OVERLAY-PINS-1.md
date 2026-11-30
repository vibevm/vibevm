# POLY-OVERLAY-PINS-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::operation_states` gives each operation its freshness (`fresh`, `stale`, `unknown`), whether it is already applied and the current state of its target; `change_freshness` folds them into the freshness of the change; and `plan_pins` computes the `vibe-change-pin/1` report of the pins `vibe change pin` would write.

**Write.** `crates/vibe-requirements/src/change/freshness.rs`, `crates/vibe-requirements/src/change/freshness_cases.rs`, `crates/vibe-requirements/src/change/mod.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::freshness_cases`

**Depends on.** POLY-OVERLAY-MODEL-2, POLY-MODEL-DIGEST, POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-requirements/src/change/model.rs` (from POLY-OVERLAY-MODEL-1: `ChangeModel`, `payload_of`, the `use vibe_dialect::Diagnostic;` line) and `crates/vibe-dialect/src/diagnostic.rs` (exists once capability POLY-DIALECT-CRATE is done: `Diagnostic` and `Severity`, re-exported from the crate root, and the constants `TARGET_EXISTS` and `TARGET_MISSING` of the public module `vibe_dialect::diagnostic`)
- `crates/vibe-requirements/src/change/model/documents.rs` (from POLY-OVERLAY-MODEL-2: `DocumentSet::{get, section, live_unit, is_taken, parent_of}`, `split_address`, `is_tombstone`, `find_section`)
- `crates/vibe-requirements/src/change/documents_cases.rs` (from POLY-OVERLAY-MODEL-2: `ID`, `SESSION`, `ADDR`, `project`, `load`)
- `crates/vibe-core/src/manifest/change/delta.rs` (`Operation`, `OperationClass`, `BasePin::as_wire`)
- `crates/vibe-specdoc/src/unit_digest.rs` (exists once capability POLY-MODEL-DIGEST is done: `vibe_specdoc::unit_digest(section: &Section) -> String`, `sha256:` plus 64 lowercase hex)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (facts BASE-PIN, PIN-COMMAND, FRESHNESS-OF-AN-OPERATION, ALREADY-APPLIED, FRESHNESS-OF-A-CHANGE, OPERATION-REPLACE, OPERATION-RETEXT)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#BASE-PIN, spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION, spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-A-CHANGE, spec://org.vibevm.core/vibevm/common/PROP-080#ALREADY-APPLIED. Status: BASE-PIN, FRESHNESS-OF-AN-OPERATION and FRESHNESS-OF-A-CHANGE become impl/done in this entry. ALREADY-APPLIED becomes impl/done in POLY-OVERLAY-PLAN-1, where a fold skips such operations.

**Decisions already made.**
- New file `freshness.rs`. Line 1: `//! Freshness of operations and changes against the current documents (PROP-080 section 4).` Line 2: `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION");`.
- Items (public ones re-exported from `change/mod.rs`; each `pub fn` carries `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#<FACT>")]` with the fact named in brackets):
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "lowercase")] pub enum Freshness { Fresh, Stale, Unknown }` with `pub fn as_str(self) -> &'static str`.
  - `#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] pub struct OperationState { pub id: String, pub class: &'static str, pub target: String, pub freshness: Freshness, pub already_applied: bool, #[serde(skip_serializing)] pub current: String }` — `current` is `absent` when no section has the target id, otherwise `unit_digest` of the section with that id (live or tombstone). Serialised, it has exactly the members `id`, `class`, `target`, `freshness`, `already_applied`.
  - `pub fn operation_states(model: &ChangeModel, docs: &DocumentSet) -> Vec<OperationState>` [FRESHNESS-OF-AN-OPERATION], one per operation in file order.
  - `pub fn change_freshness(states: &[OperationState]) -> Freshness` [FRESHNESS-OF-A-CHANGE]: over the states that are not already applied, `Stale` when any is stale, else `Unknown` when any is unknown, else `Fresh` (also when none is left).
  - `pub const PIN_PROTOCOL: &str = "vibe-change-pin/1";`, `#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] pub struct PinRow { pub id: String, pub before: Option<String>, pub after: Option<String> }`, `#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] pub struct PinReport { pub protocol: &'static str, pub change: String, pub operations: Vec<PinRow>, pub diagnostics: Vec<Diagnostic> }` (`Diagnostic` is `vibe_dialect::Diagnostic`, as in `model.rs`; its serde form is the eight-member object of PROP-081 DIAGNOSTIC-JSON).
  - `pub fn plan_pins(model: &ChangeModel, docs: &DocumentSet, refresh: bool) -> PinReport` [BASE-PIN].
  - `pub(crate) fn replaced(current: &Section, payload: &Section) -> Section` [OPERATION-REPLACE]: a clone of `payload`, then every direct child `c` of `current` that is a tombstone, has an id, and whose id is neither the payload's id nor found by `find_section` in the payload's sections, is pushed to the end of the result's `sections`, in old order.
  - `pub(crate) fn retexted(current: &Section, payload: &Section) -> Section` [OPERATION-RETEXT]: a clone of `current` with `blocks` replaced by a clone of `payload.blocks`.
  - `pub(crate) fn already_applied(op: &Operation, model: &ChangeModel, docs: &DocumentSet) -> bool` [ALREADY-APPLIED].
- Freshness of one operation: `BasePin::Unpinned` → `Unknown`; `BasePin::Absent` → `Fresh` when `docs.section(target)` is `None`, else `Stale`; `BasePin::Digest(d)` → `Fresh` when `docs.live_unit(target)` is `Some(s)` and `unit_digest(s) == d`, else `Stale`.
- Already applied (the parent of an address is its id after `#`, or `None` for a document address, via `split_address`): `add` — `live_unit(target)` is `Some(s)`, `docs.parent_of(target) == Some(<parent id>)` and `unit_digest(s) == unit_digest(&payload.section)`; `replace` — `live_unit(target)` is `Some(s)` and `unit_digest(&replaced(s, &payload.section)) == unit_digest(s)`; `retext` — same with `retexted`; `remove` — `docs.section(target)` is `None` or a tombstone; `rename` — `live_unit(target)` is `None` and `live_unit(<target before # plus # plus to_key>)` is `Some`; `move` — `live_unit(target)` is `Some` and `docs.parent_of(target) == Some(<parent id>)`. A missing payload unit (never the case for a model that read) gives `false`.
- `plan_pins`, per operation in file order: `before` = `op.base.as_wire()`. Without `refresh`, an operation that has a pin keeps it (`after = before`). Otherwise the value is the current state: for `add`, `absent` when `docs.is_taken(target)` is false, else no value and a Warning `target-exists`; for every other class, `unit_digest` of `docs.live_unit(target)`, else no value and a Warning `target-missing`. With no value, `after = before` (an existing pin is never removed). Warnings are `Diagnostic { severity: Severity::Warning, code, message, file: docs.get(<document of target>).map(|d| d.path.clone()), start_line: None, end_line: None, address: Some(target), fix: Some("check the target of this operation in delta.toml".into()) }` with `code` the constant `TARGET_EXISTS` and message `the target id is already taken, so this add gets no pin`, or the constant `TARGET_MISSING` and message `the target unit is missing, so this operation gets no pin`. The report is `PinReport { protocol: PIN_PROTOCOL, change: model.id.clone(), operations, diagnostics }`.
- Imports in `freshness.rs`, exactly: `use vibe_dialect::{Diagnostic, Severity};` (crate-root re-exports, POLY-DIALECT-CRATE-1) and `use vibe_dialect::diagnostic::{TARGET_EXISTS, TARGET_MISSING};` (the code constants live in the public module `diagnostic` and are not re-exported from the root). No code is written as a string literal in production code.
- Pure functions: nothing here reads or writes a file.
- `change/mod.rs` adds `mod freshness;`, `pub use freshness::{Freshness, OperationState, PIN_PROTOCOL, PinReport, PinRow, change_freshness, operation_states, plan_pins};` and `#[cfg(test)]` `mod freshness_cases;`.
- No `unwrap`/`expect` in production code. Both new files stay under 600 lines. clippy `-D warnings` (the `pub(crate)` helpers are used by `operation_states`).

**Tests and steps.**
1. Create `freshness.rs` and the `mod.rs` lines.
2. Create `freshness_cases.rs` with `use super::*;`, `use super::documents_cases::{ADDR, ID, SESSION, load, project};`, `use super::freshness::{replaced, retexted};` and `use super::model::find_section;` (crate-private helpers, which `use super::*` does not bring in; test 6 calls `replaced` and `retexted`, and every "find the section with that id at any depth" of this file, in the `digest` helper and in test 6, is `find_section(&doc.sections, id)`), `use vibe_dialect::Severity;` (test 5 compares severities), and `pub(super) const REPLACE_15: &str` (`pub(super)` because the fold test modules reuse it, as they reuse `ADD_LOGOUT`) with exactly these bytes:
```
<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
    <p>The system SHALL end a session after 15 minutes without activity.</p>
    <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>
    </ACTIVE-SESSION-IS-KEPT>
    <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
      <p>WHEN no request arrives for 15 minutes THEN the session ends.</p>
    </SESSION-ENDS-WHEN-IDLE>
  </IDLE-TIMEOUT>
</spec>
```
and `pub(super) const ADD_LOGOUT: &str` = `"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <LOGOUT title=\"Logout\" kind=\"req\" key=\"Logout\">\n    <p>The system SHALL end a session on request.</p>\n  </LOGOUT>\n</spec>\n"`. Helper `fn digest(session: &str, id: &str) -> String`: `vibe_specdoc::from_xml(session)`, find the section with that id at any depth, `vibe_specdoc::unit_digest`.
3. Test `operation_freshness_follows_the_pin` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION")]`. Delta built with `format!` (`{d}` = `digest(SESSION, "IDLE-TIMEOUT")`):
```
schema = 1

[[operation]]
id = "op-1"
class = "replace"
target = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT"
base = "{d}"
payload = "payload/op-1.xml"

[[operation]]
id = "op-2"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"
base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"

[[operation]]
id = "op-3"
class = "add"
target = "spec://org.fixture/alpha/common/SESSION#REMEMBER-ME"
parent = "spec://org.fixture/alpha/common/SESSION#REQUIREMENTS"
base = "absent"
payload = "payload/op-3.xml"

[[operation]]
id = "op-4"
class = "rename"
target = "spec://org.fixture/alpha/common/SESSION#LOGOUT"
to_key = "EXPLICIT-LOGOUT"
```
with payloads `("op-1.xml", REPLACE_15)` and `("op-3.xml", ADD_LOGOUT.replace("LOGOUT", "REMEMBER-ME").replace("Logout", "Remember me"))` and `SESSION`. `operation_states` gives freshness `[Fresh, Stale, Fresh, Unknown]`, all `already_applied == false`, op-1 `current == digest(SESSION, "IDLE-TIMEOUT")`, op-3 `current == "absent"`; `change_freshness == Freshness::Stale`; `serde_json::to_value(&states[0]).unwrap()` has exactly the keys `already_applied`, `class`, `freshness`, `id`, `target` and `["freshness"] == "fresh"`.
4. Test `already_applied_operations_leave_the_change_fresh` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-A-CHANGE")]`: session = `SESSION.replace("30 minutes", "15 minutes")`; delta with op-1 `replace` of `#IDLE-TIMEOUT` whose `base` is `format!("sha256:{}", "b".repeat(64))` and payload `op-1.xml` = `REPLACE_15`, op-2 `remove` of `spec://org.fixture/alpha/common/SESSION#GONE` (no base), op-3 `move` of `#LOGOUT` with `parent = "spec://org.fixture/alpha/common/SESSION#REQUIREMENTS"` (no base). All three states have `already_applied == true`; op-1 freshness is `Stale` and op-2 `Unknown` (freshness is still reported); `change_freshness == Freshness::Fresh`.
5. Test `pins_take_the_current_state_and_warn_on_missing_targets` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#BASE-PIN")]`: delta with op-1 `replace` of `#IDLE-TIMEOUT` (no base, payload `op-1.xml` = `REPLACE_15`), op-2 `remove` of `#MISSING-UNIT` (no base), op-3 `add` of `#LOGOUT` with parent `#REQUIREMENTS` (no base, payload `op-3.xml` = `ADD_LOGOUT`), op-4 `remove` of `#LEGACY-GRACE` whose `base` is `format!("sha256:{}", "a".repeat(64))`; `SESSION`. `plan_pins(.., false)` rows `(before, after)`: op-1 `(None, Some(digest(SESSION, "IDLE-TIMEOUT")))`, op-2 `(None, None)`, op-3 `(None, None)`, op-4 before and after both the `a` digest; diagnostics codes in order `["target-missing", "target-exists"]`, both `Severity::Warning`, addresses `{ADDR}#MISSING-UNIT` and `{ADDR}#LOGOUT`, and both with `file == Some("vibevm/vibespecs/common/SESSION.xml".into())` (the document exists). `protocol == "vibe-change-pin/1"`, `change == ID`. `plan_pins(.., true)` gives op-4 `after == Some(digest(SESSION, "LEGACY-GRACE"))`.
6. Test `replace_keeps_tombstone_children_of_the_old_unit` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-REPLACE")]`: parse `SESSION.replace("      <SESSION-ENDS-WHEN-IDLE title=\"Session ends when idle\" kind=\"scenario\" key=\"Session ends when idle\">\n        <p>WHEN no request arrives for 30 minutes THEN the session ends.</p>\n", "      <SESSION-ENDS-WHEN-IDLE title=\"Session ends when idle\" key=\"Session ends when idle\">\n        <status stage=\"spec\" state=\"void\"/>\n")` and `REPLACE_15.replace("    <SESSION-ENDS-WHEN-IDLE title=\"Session ends when idle\" kind=\"scenario\" key=\"Session ends when idle\">\n      <p>WHEN no request arrives for 15 minutes THEN the session ends.</p>\n    </SESSION-ENDS-WHEN-IDLE>\n", "")`; `replaced(<IDLE-TIMEOUT of the first>, <section of the second>)` has child ids `["ACTIVE-SESSION-IS-KEPT", "SESSION-ENDS-WHEN-IDLE"]`, the second being the old tombstone; `retexted` of the same pair keeps the first's two children and takes the payload's paragraph. Then in `PROP-080-overlay-operations-and-fold.xml` replace `<BASE-PIN fact="true" status="spec/done">`, `<FRESHNESS-OF-AN-OPERATION fact="true" status="spec/done">` and `<FRESHNESS-OF-A-CHANGE fact="true" status="spec/done">` with the same text ending in `status="impl/done">`. Run the check, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** Writing `delta.toml` (POLY-OVERLAY-PINS-2 plans the bytes, POLY-OVERLAY-PINS-3 writes them), the `vibe change check` members (POLY-OVERLAY-PINS-4), and the fold.

Entries that write `crates/vibe-requirements/src/change/mod.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
