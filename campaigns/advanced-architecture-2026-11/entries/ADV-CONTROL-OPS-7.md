# ADV-CONTROL-OPS-7

Planned at commit `9d8428d07`; revised for scoped operation history on 2026-11-28.

**Outcome.** Before a genuinely new recorded invocation, best-effort retention removes validated, unowned terminal history older than 30 days and retains the 200 newest eligible prior terminal records; running/lost/invalid/actively owned records remain. Queries, replay and refusals never prune. Deletion expires duplicate-ID history; it does not prove effects absent or permit safe mutation retry.

**Write.** `crates/vibe-cli/src/composition/operation.rs`, `crates/vibe-cli/tests/cli_operation_retention.rs`, `vibevm/vibespecs/common/PROP-073-source-decisions-and-operation-effects.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_operation_retention`

**Test.** Four tests: age/count boundaries; protected/invalid records; replay/refusal/query preservation; concurrent prune/replay ownership. Counts in the fixtures below count JSON records only, never lock files.

**Read first.** OPS-4's canonical home, per-ID guard and atomic publication; OPS-5's validated read/all; OPS-6's duplicate decisions; timestamp parse_unix_utc/format_unix_utc; cli_operations_query.rs; tools/cargo-test-ran.sh.

**Steps.**
1. Add KEEP_DAYS=30, KEEP_RECORDS=200 and best-effort prune(home, active_id). If current time is unparseable, skip pruning rather than using zero. Enumerate regular nonlinked *.json records, validating each with OPS-5's validator. Unlike user-facing all(), retention skips and preserves invalid/unreadable entries without declaring a successful full scan; never derive an unvalidated deletion path from embedded ID. Only valid terminal entries with ended timestamps are eligible; no fallback from missing ended to started. Keep running/lost, including remotely running and locally dead-but-still-running-on-disk, untouched.
2. Rank valid prior terminal records by started descending then id descending. Select age candidates with ended strictly before now-30 days, then count candidates outside the newest 200 of the remainder. For each candidate take the same nonblocking per-ID OS guard as OPS-4; skip on contention/error, never wait while holding another ID. Re-read and revalidate under that guard, requiring the same snapshot (ID, state, timestamps and bytes) before removing the validated path. Preserve changed/missing/replaced entries. Keep lock files permanently; never unlink them as retention. Best-effort contention may leave more than 200; no global snapshot/count guarantee under concurrent starts.
3. Call prune only for an absent ID, after OPS-6 decisions and while owning the new ID, immediately before its Running publication. Never prune active_id. Thus a quiescent run keeps 200 prior terminal records plus its new record; it is not a hard 200 total cap. Failed new publication may still have pruned old eligible history; that bounded maintenance is explicit, not a command effect rollback.
4. Tests. (1) Plant 205 terminal KEEP records at now-3600-i*60 and OLD-ONE at 40 days, plus STILL-RUNNING. Start NEW-ONE with transfers: KEEP-000..199, STILL-RUNNING and NEW-ONE remain, KEEP-200..204/OLD-ONE disappear: 202 JSON files. Exercise exactly-30-day boundary with a fixed injected clock so equality is retained. (2) Plant lost, remote-running, invalid terminal timestamps, filename-ID mismatch, linked entry and held-guard terminal; prove each preserved and no outside target removed. (3) Snapshot old records before show/list, matching replay and conflict/running/unknown refusals; all bytes unchanged and no pruning. (4) Barrier-hold an old terminal's ID guard during prune and prove it is not deleted; release and allow later eligible cleanup. Exercise candidate replacement between scan/recheck and prove replacement survives. No sleeps; deterministic seams in operation.rs and existing OS guards only.
5. Run cargo-test-ran.sh for cli_operation_retry, cli_operation_record and cli_operations_query, then cargo fmt/clippy for vibe-cli and <=600-line source check. Flip only OPERATION-RETENTION.

**Decisions already made.**
- Operations list/show (including the ops alias) bypass recorder begin and retention, even when a new global `--operation-id` is supplied: the ID is not allocated or used to dispatch effects. In the listing test supply a fresh ID with `--json`, compare names/bytes before and after, and assert no record is created or pruned.
- These are bounded temporary invocation records, not a durable deduplication ledger or retained project evidence. After pruning a missing ID is indistinguishable from never recorded; clients must not use ID reuse to justify re-executing an uncertain effect.
- Evidence requiring durable retention belongs with its existing project/writer owner, independently of this cache. No new journal, retention tombstones, clear verb or config knobs.
- Snapshot validation and per-ID nonblocking locks protect replay/active ownership, not global cross-ID effects or multi-repository atomicity.

**Not in this entry.** No deletion of running/lost/invalid records, no orphan-temp or lock-file collection, no writer recovery and no global retention lock.

**Depends on.** ADV-CONTROL-OPS-6

**Spec edit (apply as a step of this entry).** OPS-1 declares the best-effort prior-terminal limit, exemptions and expiry boundary; set OPERATION-RETENTION to impl/done only after these tests.

Run serially after OPS-6 and before OPS-8; all share operation.rs and PROP-073.
