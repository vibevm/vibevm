# POLY-OVERLAY-PINS-4

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Each change row of the `vibe-change-check/1` document gains `freshness` (null without operations) and `operations` (id, class, target, freshness, `already_applied`), and a change whose freshness is `stale` or whose delta cannot be read does not pass.

**Write.** `crates/vibe-requirements/src/change/check.rs`, `crates/vibe-requirements/src/change/check_freshness_cases.rs`, `crates/vibe-requirements/src/change/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::check_freshness_cases`

**Depends on.** POLY-OVERLAY-PINS-1, ADV-SDD-CHANGE-READ-2

**Read first.**
- `crates/vibe-requirements/src/change/check.rs` (from ADV-SDD-CHANGE-READ-2: `check_changes(selected: &vibe_workspace::SelectedWorkspace, ids: &[String]) -> Result<ChangeCheck, SavedChangeError>`, `ChangeCheck { protocol, passed, changes }`, `ChangeCheckRow { id, passed, problems }`, the per-id loop that calls `change_report`)
- `crates/vibe-requirements/src/change/freshness.rs` (from POLY-OVERLAY-PINS-1: `operation_states`, `change_freshness`, `Freshness`, `OperationState`)
- `crates/vibe-requirements/src/change/model.rs` (from POLY-OVERLAY-MODEL-1/2: `read_change_model`, `read_documents`, `ModelError`)
- `crates/vibe-requirements/src/change/documents_cases.rs` (from POLY-OVERLAY-MODEL-2: `ID`, `ADDR`, `SESSION`, `project`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (fact CHANGE-CHECK-SHOWS-FRESHNESS)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS (the JSON members and the failing row). No status change here: the fact becomes impl/done with the text lines in POLY-OVERLAY-PINS-5.

**Decisions already made.**
- `ChangeCheckRow` gains two fields after `problems`: `pub freshness: Option<crate::change::Freshness>` and `pub operations: Vec<crate::change::OperationState>`. Serialised, `freshness` is the word or `null`, and each operation has exactly `id`, `class`, `target`, `freshness`, `already_applied` (`OperationState` skips `current`). Find every struct literal of `ChangeCheckRow` with `grep -rn "ChangeCheckRow {" crates` and give each the two fields; the literal in `check_changes` is expected to be the only one.
- In `check_changes`, for each id whose `change_report` succeeded (an id whose report failed keeps exactly its existing problem, no second one): `read_change_model(selected, id)` then `read_documents(selected, &model)`. An error of either adds one problem, the error's `Display` text, and leaves `freshness: None, operations: Vec::new()`. Otherwise `operations = operation_states(&model, &docs)`; `freshness = None` when `operations` is empty, else `Some(change_freshness(&operations))`; when it is `Some(Freshness::Stale)` add the problem `freshness is stale`. `unknown` and `fresh` add nothing. The row's `passed` stays "no problems", so a stale change fails the check and `vibe change check` exits 1 through its existing exit rule.
- The check still writes nothing and never pins (FRESHNESS-DEFAULT-IS-NOT-FRESH).
- `check.rs` stays under 600 lines (`wc -l` before and after). No `unwrap`/`expect` in production code. clippy `-D warnings`.

**Tests and steps.**
1. Edit `ChangeCheckRow` and `check_changes` as decided.
2. In `change/mod.rs` add `#[cfg(test)]` `mod check_freshness_cases;`. Create `check_freshness_cases.rs` with `use super::*;` and `use super::documents_cases::{ADDR, ID, SESSION, project};`, and a helper `fn check(root: &tempfile::TempDir) -> ChangeCheck` = `check_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap(), &[ID.to_string()]).unwrap()`, and `fn digest(id: &str) -> String` (parse `SESSION` with `vibe_specdoc::from_xml`, find the section, `vibe_specdoc::unit_digest`).
3. Test `check_reports_operation_freshness` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS")]`: delta `format!("schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\nbase = \"{}\"\n\n[[operation]]\nid = \"op-2\"\nclass = \"rename\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LOGOUT\"\nto_key = \"EXPLICIT-LOGOUT\"\n", digest("LEGACY-GRACE"))`, no payloads, `SESSION`. The row has `passed == true`, `freshness == Some(Freshness::Unknown)`, operation ids `["op-1", "op-2"]` with freshness `[Fresh, Unknown]` and `already_applied` false; `serde_json::to_value(&check).unwrap()["changes"][0]["freshness"] == "unknown"` and `["changes"][0]["operations"][0]` is an object with exactly the keys `already_applied`, `class`, `freshness`, `id`, `target`.
4. Test `stale_change_fails_the_check` (same edge): the op-1 table alone with `base = "sha256:` followed by 64 `a` and `"` (build it with `format!("sha256:{}", "a".repeat(64))`). The row has `passed == false`, `freshness == Some(Freshness::Stale)` and `problems == ["freshness is stale"]`; `check.passed == false`.
5. Test `empty_and_unreadable_deltas` (same edge): delta `schema = 1\n` gives `passed == true`, `freshness == None` and JSON `["changes"][0]["freshness"] == serde_json::Value::Null`; delta `schema = 7\n` gives `passed == false` and one problem that starts with `violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS`.
6. Run the check, then `cargo test -p vibe-requirements --lib change::` (the base change tests, `drift_cases` included, stay green), `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** The text lines of `vibe change check` (POLY-OVERLAY-PINS-5), dialect changes in the check (POLY-LINK-CHANGES), and writing pins.

Entries that write `crates/vibe-requirements/src/change/mod.rs` or `check.rs` run one after another.
