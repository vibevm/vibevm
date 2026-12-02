# VSDD-FOUNDATION-LOCAL-CHANGE-3

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The shared check report distinguishes a valid local declaration from unreadable, stale or missing operations.

**Write.** `crates/vibe-requirements/src/change/check.rs`, `crates/vibe-cli/tests/cli_change_check_freshness.rs`, `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`, `crates/vibe-requirements/src/change/read.rs`, `crates/vibe-requirements/src/change/drift.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_change_check_freshness foundation_local_check`

**Depends on.** `VSDD-FOUNDATION-LOCAL-CHANGE-2`

**Read first.**
- `crates/vibe-requirements/src/change/check.rs`: ChangeCheckRow, native_row, dialect_row and resolution error literal.
- `crates/vibe-requirements/src/change/freshness.rs`: operation_states and change_freshness.
- `crates/vibe-requirements/src/change/model.rs`: DocumentSet::live_unit.
- `crates/vibe-cli/tests/cli_change_check_freshness.rs`: fixture and subprocess.
- `crates/vibe-cli/tests/change_support/mod.rs`: UserScratch-backed ChangeWorld.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE`. Status: `PROP-071#CHANGE-ORIGIN-CAPTURE` becomes impl/done in this entry.

**Decisions already made.**
- Add pub origin_freshness: Option<&'static str> with skip_serializing_if Option::is_none. Local valid declaration Some("none"), bound/dialect/unresolved None. Report per changes[] row; freshness remains an independent operation state. Never mark parse failure local merely because no origin rows were produced.
- Baseline file lines (0 = new): crates/vibe-requirements/src/change/check.rs (169), crates/vibe-cli/tests/cli_change_check_freshness.rs (64), crates/vibe-requirements/src/change/read.rs (162), crates/vibe-requirements/src/change/drift.rs (148). Keep src files under 600 lines; maximum 500 changed lines. No production unwrap/expect in gated crates; start each new Rust module with specmark::scope! at the first fact above, annotate public functions with #[spec(implements = URI)] and tests with verifies. Compiled doctests for public lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Set origin_freshness in all three ChangeCheckRow constructions. Factor declaration-only parsing from read_saved_change in read.rs. Classify origins immediately from that validated declaration; pass it into remaining reads so an input, work, delta, payload or document failure still reports none for a local. Do not infer this from change_report success. In drift.rs::origin_rows return an empty vector before opening or parsing vibe.lock for an empty declaration. Do not skip checked_operations on local changes; preserve aggregate stale handling, fail unreadable payload/change, and surface missing live target of local unapplied replace/retext/rename/move (missing remove may already be applied). For unapplied add/move require an existing destination parent: fragmentless means an observed document; with a fragment require a live parent unit. A new add target need not exist. No new diagnostic code. Use retained document set before it goes out of scope; preserve bound behavior and already-applied exemption.
2. Add foundation_local_check: create local scaffold, check --json returns passed true with origin_freshness none. Add invalid delta then valid unpinned retext with missing target with a valid payload file, then with that file removed in a second case: exit 1 while retaining local status; add pinned stale retext with valid payload -> exit 1; valid bound row has no new member. Assert malformed manifest row does not claim local. A valid local with malformed unrelated vibe.lock passes; missing normative input still fails with none. Cover absent parent unit and absent parent document for unapplied add/move, missing add target under a present parent passes, and already-applied exemptions remain unchanged. CLI and MCP call same check_changes.
```text
change new --title Local --id local-demo
--json change check local-demo
{"origin_freshness":"none"}
```
3. Change only the start-tag status from spec/done to impl/done on `PROP-071#CHANGE-ORIGIN-CAPTURE` in the listed PROP files.

**Not in this entry.** Inferring fold readiness or introducing an aggregate origin enum on historical bound reports.

Entries that write `crates/vibe-requirements/src/change/check.rs`, `crates/vibe-cli/tests/cli_change_check_freshness.rs`, `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`, `crates/vibe-requirements/src/change/read.rs`, `crates/vibe-requirements/src/change/drift.rs` run one after another.
