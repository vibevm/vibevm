# POLY-OVERLAY-PINS-5

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe change check` prints one line per operation with its id, class, target and freshness, marks an already applied operation, exits 1 when a change is `stale` and 0 when it is `unknown` or `fresh`, and writes nothing.

**Write.** `crates/vibe-cli/src/commands/change/mod.rs`, `crates/vibe-cli/tests/cli_change_check_freshness.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_check_freshness`

**Depends on.** POLY-OVERLAY-PINS-4, POLY-OVERLAY-PINS-3, ADV-SDD-CHANGE-READ-3

**Read first.**
- `crates/vibe-cli/src/commands/change/mod.rs` (from ADV-SDD-CHANGE-READ-3): the private `fn check(ctx: &crate::output::Context, args: crate::cli::ChangeCheckArgs) -> anyhow::Result<Option<u8>>`, whose text form writes per change `<id> passed` or `<id> failed`, then `  <problem>` per problem, and the last line `<n> passed, <m> failed` (`grep -n "passed, " crates/vibe-cli/src/commands/change/mod.rs` finds it), and which returns `Ok(Some(crate::exit_code::GENERAL))` when its document has `passed == false`
- `crates/vibe-requirements/src/change/check.rs` (from POLY-OVERLAY-PINS-4: `ChangeCheckRow::{freshness, operations}`)
- `crates/vibe-requirements/src/change/freshness.rs` (from POLY-OVERLAY-PINS-1: `OperationState`, `Freshness::as_str`)
- `crates/vibe-cli/tests/overlay_support/mod.rs` (from POLY-OVERLAY-PINS-3: `Overlay`, `ID`, `ADDR`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (fact CHANGE-CHECK-SHOWS-FRESHNESS)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS. Status: CHANGE-CHECK-SHOWS-FRESHNESS becomes impl/done in this entry.

**Decisions already made.**
- Only `fn check` in `crates/vibe-cli/src/commands/change/mod.rs` changes. After the problem lines of each change, its text form writes one line per element of `row.operations`, in order: `  op <id> <class> <target> <freshness>` (`freshness.as_str()`), followed by ` already-applied` when `already_applied` is true, then `\n`. Nothing else in the text changes; the JSON output is the library document printed with `println!` and needs no edit.
- The exit rule does not change: `check` returns `Ok(Some(crate::exit_code::GENERAL))` after printing its document when the document has not passed, and `Ok(None)` otherwise; POLY-OVERLAY-PINS-4 makes a stale change fail with the problem `freshness is stale`. Do not turn it into an error (`bail!`): exit 1 here carries no error message.
- No `unwrap`/`expect` in production code. The edited file stays under 600 lines (`wc -l`). clippy `-D warnings`.

**Tests and steps.**
1. Add the operation lines to the renderer.
2. Create `crates/vibe-cli/tests/cli_change_check_freshness.rs` with `mod overlay_support;` and `use overlay_support::*;`.
3. Test `check_prints_operation_freshness_and_exits_one_when_stale` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS")]`: `Overlay::new(&format!("schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\nbase = \"sha256:{}\"\n", "a".repeat(64)), &[])`; take `snapshot()`; `vibe(&["change", "check", ID])` has `status.code() == Some(1)` and stdout contains the line `  op op-1 remove spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE stale`; `snapshot()` is unchanged.
4. Test `check_marks_already_applied_and_passes_when_unknown` (same edge): `Overlay::new("schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#GONE\"\n\n[[operation]]\nid = \"op-2\"\nclass = \"rename\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LOGOUT\"\nto_key = \"EXPLICIT-LOGOUT\"\n", &[])`; `vibe(&["change", "check", ID])` succeeds (exit 0) and stdout contains `  op op-1 remove spec://org.fixture/alpha/common/SESSION#GONE unknown already-applied` and `  op op-2 rename spec://org.fixture/alpha/common/SESSION#LOGOUT unknown`; `vibe(&["--json", "change", "check", ID])` succeeds and its JSON has `changes[0]["freshness"] == "unknown"` and `changes[0]["operations"][0]["already_applied"] == true`.
5. In `PROP-080-overlay-operations-and-fold.xml` replace `<CHANGE-CHECK-SHOWS-FRESHNESS fact="true" status="spec/done">` with `<CHANGE-CHECK-SHOWS-FRESHNESS fact="true" status="impl/done">`.
6. Run the check, then `cargo test -p vibe-cli --test cli_change` (the base check tests stay green), `cargo fmt -p vibe-cli` and `cargo clippy -p vibe-cli --all-targets -- -D warnings`.

**Not in this entry.** Any change to the check library, the MCP tool `change_query` (its JSON follows the library document by construction), and dialect changes.

Entries that write `crates/vibe-cli/src/commands/change/mod.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another (ADV-SDD-CHANGE-WRITE-3..6 and POLY-OVERLAY-PINS-3, PLAN-5 and CLOSE-3 also write `mod.rs`).
