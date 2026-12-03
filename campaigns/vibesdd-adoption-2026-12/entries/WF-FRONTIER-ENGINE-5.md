# WF-FRONTIER-ENGINE-5

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Locate implementation anchors by item name.

**Outcome.** A session advances or replays one issued step and halts repeat repairs on observed evidence.

**Write.** `crates/vibe-workflow/src/frontier.rs`, `crates/vibe-workflow/src/frontier/recipe.rs`, `crates/vibe-workflow/src/frontier/tests.rs`, `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --lib frontier::tests::frontier_uses_observations_and_halts -- --exact`

**Depends on.** WF-FRONTIER-ENGINE-4, WF-PORTABLE-STORE-5, WF-FRONTIER-ENGINE-2

**Read first.** STORE-2 transact/status, STORE-3 pending publication, ENGINE-2 decision freshness, ENGINE-3 process/review/run observations and ENGINE-4 snapshot comparison; PROP-093 frontier.

**Spec.** <spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER>. Status: WF-IDEMPOTENT-FRONTIER becomes impl/done in this entry.

**Decisions already made.** Budget ≤500 changed authored lines; maximum 600 lines per Rust file. Use `specmark::scope!` and exact `implements` edges on the implementing items, doctests on public exports, no `.unwrap()`/`.expect()` in domain code; `cargo fmt`, clippy `-D warnings`, `cargo xtask conform check` with zero new findings. Only the lead regenerates `specmap.json`.

**Tests and steps.**
1. Wire `frontier::{start,next,submit_decision}` to store transactions and typed `WorkflowRefusal`. Support only generic bridge: require selected consumer manifest and Git base before creation; refuse other tracks without allocating state. First read-only prompt inspects manifest with evidence `{"change_id":null}` for no open change or an existing native ID selected without writing. For null issue a separate creation prompt with deterministic safe ID derived from session and explicit write_area `vibevm/vibespecs/changes/<id>/`; only ACK this step with `{"change_id":"<id>"}` matching an actual newly created selected native change. No process_status before selection. Post-change, derive next prerequisite from ordered artifacts/needs, positive gates, typed review, revision-bound observed tests and owner gate. Missing required base/manifest/document refuses, never counts as completion.
2. Persist issue snapshot, logical step and previous step, prompt, evidence, decision, retries and newly issued generation together before emitting. One outstanding prompt. Without ACK return it without mutation. Exact last request replays before generation checks; distinct delayed ACK for old logical step OR old issued token refuses stale predecessor. Lost observed CAS refuses concurrent advance. Check ENGINE-4 before advancing, and ENGINE-2 actual material immediately before effect/destructive instruction. Normal pause returns sheet/digests, explicit unconfirmed pass refuses. Store status is observational.
3. Fingerprint canonical `{step_id,predicate,missing}` with sorted semantic missing IDs; ignore time/run/attempt. Repeated fingerprint or exhausted max_retries (default 3 per step) yields `halted-repeat`, `WF-REPEAT-HALT`, missing input and a concrete resume command with current issued generation, step, session and evidence argument. No automatic retry. Changed evidence via explicit current-token ACK may resume; reset history only at a new step. All five outcomes distinct, completed never means accepted.
4. In `frontier_uses_observations_and_halts` start with **no** open change, replay start/next after lost stdout, inspect, issue bounded creation, create actual named change without reseeding, consume real observer and area checks. Test unobserved positive, repair replay, two distinct committed repairs followed by delayed ACK of the earlier token, identical-fingerprint halt despite changed run ID, four distinct failures, explicit repaired evidence, waiting for actual approval, and completion only with observed pass for current bytes. Assert unchanged generation on refusal and surviving outside edit. Use the status-only fold below in the pinned frontier section; lead verifies the trace edge.

On the proving test named in Check attach `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]`; annotate its production implementation with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]`. In the pinned enclosing section of the PROP, change only this fact’s `status` from `spec/done` to `impl/done` once its named proof passes, preserving `requires="implementation,verification"` byte-for-byte per `PROP-043#TERMINAL-FOLD-LAW`.

Entries that write crates/vibe-workflow/src/frontier.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml run one after another.
