# WF-FRONTIER-ENGINE-3

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The frontier observes typed process and review gates and test runs for the selected revision.

**Write.** `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/frontier.rs`, `crates/vibe-workflow/src/frontier/observe.rs`, `crates/vibe-workflow/tests/frontier_observes_selected_revision.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test frontier_observes_selected_revision frontier_observes_selected_revision -- --exact`

**Depends on.** WF-PORTABLE-STORE-5, WF-FRONTIER-ENGINE-2

**Read first.** `crates/vibe-workflow/src/state.rs` (Store::transact), `crates/vibe-workflow/src/decision.rs` (confirm), `crates/vibe-requirements/src/process.rs` (process_status, ArtifactStatus), `crates/vibe-requirements/src/change/review/report.rs` (review_change, ReviewOperation), `crates/vibe-requirements/src/coverage/evidence.rs` (parse_evidence), `crates/vibe-workspace/src/discovery.rs` (Workspace::discover_selected), `crates/vibe-trace/src/providers.rs` (HostTraceCoverage), `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml` (WF-IDEMPOTENT-FRONTIER).

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER>.

**Decisions already made.**
- Target ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]` with the exact Spec URI, doctests on public items in `src/lib.rs`, no `.unwrap()` or `.expect()` in domain code, `cargo fmt`, clippy `-D warnings`, zero new conform findings. Lead regenerates `specmap.json`. All workflow Rust paths in Write were absent (0 lines) at the planned commit.
- Export a typed, read-only `frontier::observe` adapter. No process query until an actual selected open change exists. For post-change call `process_status(project, change, true)` and `review_change(selected, id, actual_target, true, today, &HostTraceCoverage)`. Follow authored artifact needs and gate order; present/review-recorded is not approval; not-applicable is not a required positive. Require resolved target_oid, matching subject, fresh typed operations and no refusal/open question before fold.

**Tests and steps.**
1. Join a selected verifies edge to unique mapped crate, symbol and relative test file. Do not accept client JSON saying pass. Run the recipe-selected test in an isolated checkout of the exact selected immutable target via a fixed local test adapter (no command from evidence). Capture exact test identity, content digest, target OID and nonzero executed matching test count and passing outcome in a locally held run witness. Use `parse_evidence` / `observed_rows` for legacy row shape/clean map joins, but additionally check trusted run origin and selected test bytes against the revision blob. Re-read before consumption. Missing run, stale map, zero-test filter, ambiguous symbol, unavailable runner or dirty selected test cannot satisfy the predicate.
2. In `frontier_observes_selected_revision`, seed an actual Git consumer/change, selected process, typed operations and one traced test. Run the tiny test offline for the positive case. Keep OID and symbol fixed and edit the selected test: reject projection of the old pass. Negative controls: arbitrary submitted pass JSON without a run, edge without a run, wrong subject, absent artifact, not-applicable gate, stale operation, and an unresolved question. Distinguish missing prerequisite from failed evidence. No new state, retry or prompt here.

**Not in this entry.** Worktree snapshots (ENGINE-4), issuing transitions and flipping the frontier fact (ENGINE-5).

Entries that write crates/vibe-workflow/src/lib.rs run one after another. Entries that write crates/vibe-workflow/src/frontier.rs run one after another.
