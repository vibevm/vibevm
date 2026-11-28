# ADV-CONTROL-OPS-8

Planned at commit `9d8428d07`; revised for scoped operation history on 2026-11-28.

**Outcome.** Under --json a lifecycle Busy refusal adds project_busy, root and holder {pid, machine, started, operation}, preserving exit 1. operation is a unique conservatively correlated active recorded invocation, otherwise null; PID/machine alone never select an arbitrary historical ID. Correlation is diagnostic, not mutation authority or recovery evidence.

**Write.** `crates/vibe-cli/src/output/structured.rs`, `crates/vibe-cli/src/composition/operation.rs`, `crates/vibe-cli/tests/cli_operation_busy.rs`, `vibevm/vibespecs/common/PROP-073-source-decisions-and-operation-effects.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_operation_busy`

**Test.** Three cases: correlated active holder, unrecorded/unprovable holder, and ambiguous/stale/foreign candidates. The first uses a real held operation guard, not merely a planted Running JSON file.

**Read first.** output/structured.rs stamp_structured_error/stamp_user_project; orchestrator install/lease.rs acquire_lease; OPS-2's Busy/LeaseHolder and lease tests; OPS-4's record_home/guard; OPS-5's validated read/all; cli_lifecycle_lease.rs canonical/hold; tools/cargo-test-ran.sh.

**Steps.**
1. Add best-effort running_id(holder, root) -> Option<String> in operation.rs. Read only validated records from pinned canonical record_home; any scan error yields None, never masks the original Busy. Require exactly one candidate with on-disk Running, holder pid and machine, matching home, valid record.started <= holder.started, and independently held per-ID OS guard (open the already-existing lock without create, validate regular/nonlinked path identity, and nonblocking-probe for contention; release immediately when acquisition succeeds). Do not use a probing helper that creates missing lock files. Never steal/delete a lock or probe remote PIDs. Record.started and holder.started describe different events; do not require equality or change OPS-2's timestamp contract.
2. Require a provable target match to the canonical Busy root as well: restrict this first correlation to the known project-install argv shape, resolving its explicit --path (relative to stored canonical cwd) or its unambiguous cwd project root without executing commands. Do not guess targets from arbitrary strings, package names or lexical path prefixes. Unsupported shapes, changed/unresolvable paths, foreign machines, multiple candidates, no held guard or ambiguous time/scope give None. If implementing this narrow proof requires command-specific discovery beyond existing parsing helpers, conservatively return None instead of expanding into a second target resolver. Absence of correlation is an allowed result, not a failure of lease holder reporting.
3. In stamp_project_busy, downcast through err.chain() to LifecycleLeaseError::Busy (if let because non_exhaustive). Insert code project_busy, root display, holder null when absent, otherwise existing pid/machine/started plus operation from running_id. Call after stamp_user_project. Do not overwrite the exit code, perform effects or alter human text. Read/query/correlation never prune.
4. Tests. (1) Hold the real lifecycle lease in parent; read its actual holder timestamp. Plant a validated Running record with matching pid/machine/home, started no later than that timestamp, canonical project cwd and supported explicit install --path args. Hold its OPS-4 guard in parent. A child --json install --path project --assume-yes exits 1 and returns project_busy, canonical root, original holder fields and the planted ID. (2) Same real lease without a recorded guarded invocation gives operation null; absent/unreadable holder metadata still yields code/root and null holder where OPS-2 permits. (3) Table-drive stale start/guard, wrong scope, foreign home/machine, invalid record and two matching guarded records: operation null, exit unchanged, no files changed. A planted unguarded Running file must not correlate. No reliance on filesystem iteration order or sleeps.
5. Run cargo-test-ran.sh for cli_lifecycle_lease, cli_operation_record, cli_operations_query, cli_operation_retry and cli_operation_retention; cargo fmt/clippy for vibe-cli; structured.rs and operation.rs each <=600 lines. Flip only BUSY-HOLDER-ENVELOPE after gates pass.

**Decisions already made.**
- Busy holder file remains OPS-2's pid/machine/acquisition-start metadata. No holder schema expansion or hidden claim that its started equals invocation start.
- operation is nullable and best-effort. Even a correlated invocation ID is not proof that the lease is still held by the time the client reads the response, nor that any effect completed.
- Keep original Busy diagnostics when operation history is unavailable, malformed or ambiguous. This must not turn a project_busy/1 into a query failure.

**Not in this entry.** No new refusal/remedy fields, other stable codes, exit changes, generic target resolver, second journal, lease schema rewrite or cross-home correlation.

**Depends on.** ADV-CONTROL-OPS-2, ADV-CONTROL-OPS-7

**Spec edit (apply as a step of this entry).** OPS-1 declares conservative nullable BUSY-HOLDER-ENVELOPE correlation; set it to impl/done only after the tests. Run last in the serial OPS chain.
