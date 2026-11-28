# ADV-CONTROL-OPS-6

Planned at commit `9d8428d07`; revised for scoped operation history on 2026-11-28.

**Outcome.** A duplicate ID may read back a validated terminal historical outcome in the same home/machine/cwd with matching non-sensitive stored arguments, without executing again. Changed scope/arguments, unverifiable secret-bearing input, live ownership, unreadable history and lost/unknown effects refuse before effects. Same-ID concurrent callers cannot both execute. Historical replay never grants a new mutation or proves current project state.

**Write.** `crates/vibe-cli/src/composition/operation.rs`, `crates/vibe-cli/tests/cli_operation_retry.rs`, `vibevm/vibespecs/common/PROP-073-source-decisions-and-operation-effects.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_operation_retry`

**Test.** Eight cases: terminal historical replay, argument conflict, scope conflict, sensitive-input refusal, running refusal, lost/unknown refusal, invalid-record refusal, concurrent exclusion. Terminal replay covers finished/failed/stopped in one table-driven test. Do not assert a hardcoded libtest summary count.

**Read first.** OPS-4's operation guard/begin/finish/redaction, OPS-5's validated read/all/observed, sink out_line/err_line, cli_operation_record.rs, cli_operations_query.rs, tools/cargo-test-ran.sh. Read the existing migration_planning/migration_application owners only if proposing a command-specific recovery integration; none is required here.

**Steps.**
1. Reuse OPS-4's per-home/ID OS guard, acquired before reading and retained through replay/refusal or final publication. No new lock scheme. Replace operation_id_exists only: read the record with OPS-5 validation. Any parse/protocol/path/identity/state-shape error gives operation_record_unreadable/2 and preserves bytes. An absent record may start as in OPS-4. Guard contention gives operation_running/2 even before a Running record is visible.
2. After shared validation has already rejected a stored foreign home as operation_record_unreadable/2, compare machine, cwd and stored argv; any mismatch here gives operation_id_conflict/2 without echoing old argv. This is a conservative invocation-scope check, not an intent identity. A moved executable is irrelevant (argv excludes it), but a moved checkout or settings root is not interchangeable. Where any argv contains --set (split or equals), or credential redaction changed the input, equality is not verifiable: operation_identity_unverifiable/2, even when the masked values look equal. Never persist a raw secret or a digest of it. The remedy is `vibe operations show ID --json` to retrieve history, not resubmission with a fresh ID to bypass uncertainty.
3. Apply observed only for diagnostics. Running (alive/unknown/remote) gives operation_running/2. Lost, including local Running with a demonstrably gone PID, gives operation_outcome_unknown/2. Preserve original record, documents and timestamps in both cases. Explain that effects may be partial and the user must inspect the owner-specific state/recovery path; there is no generic resume, automatic replacement or safe rerun inferred from process death. Even an apparently read-only command is not automatically rerun here: a future explicitly classified owner can prove that separately.
4. For validated Finished, Failed or Stopped history matching step 2, emit only its stored redacted documents and non-null error; return its validated recorded exit (0..255, reflecting current CLI ExitCode capture). Do not substitute 1 for a missing/invalid exit: that is malformed history and must refuse. No command dispatch, capture, ACTIVE, pruning or file rewrite. Failed/stopped replay describes a past invocation that may have partial effects; it does not attempt repair. Missing direct-println output stays missing. An empty transcript is valid historical metadata, not proof that no effects happened. Explicit show works even when automatic matching is unverifiable.
5. Eight tests, using isolated homes/projects and existing spawn helpers. (1) Table-drive terminal finished/failed/stopped records and assert stored document/error/exit replay with unchanged bytes; for real successful install remove lifecycle.toml and prove replay does not recreate it. (2) Change --offline: conflict before effects. (3) Same relative argv in another cwd: conflict; also cover foreign machine as scope conflict. A record copied from another home fails the shared reader first (`operation_record_unreadable`); do not weaken or bypass that validation. (4) Same and different --set values and credential-bearing URLs both refuse unverifiable, preserve bytes and never leak supplied values; explicit show still returns scrubbed history. (5) Running record with parent PID refuses. (6) Plant Running with a waited child PID after creating a partial-effect sentinel, plus explicit Lost in a table: unknown refusal preserves sentinel and record and creates no second effect. (7) Table-drive malformed JSON/protocol, wrong filename ID/home, invalid terminal exit/timestamps. (8) Reuse a held OS-guard barrier to race two matching invocations; one executes, the other refuses or reads the completed terminal outcome after release, never dispatches twice. Assert observable effect count/record identity, not only exit statuses. No sleeps as synchronization.
6. Run cargo-test-ran.sh for cli_operation_record and cli_operations_query, cargo fmt and clippy for vibe-cli; operation.rs remains <=600 lines. Flip only OPERATION-RETRY after tests pass.

**Decisions already made.**
- Terminal response retrieval is safe because it performs no command effect. It is not effect recovery, a refreshed query, a new authorization or exactly-once semantics.
- Secret redaction deliberately destroys equality evidence. Refusal plus explicit show is smaller and safer than a second intention-token protocol.
- Existing writer/migration owners retain target/base/authority/grant validation and recovery. Before any future mutation retry, classify safe read, provably idempotent effect, owner-recoverable effect, or external unknown outcome; partial/unknown require owner inspection, not this invocation history.
- A new ID does not establish that an unresolved prior effect is safe to repeat. No cross-ID/cross-home deduplication or global atomicity is claimed.

**Not in this entry.** No lost-record replacement, generic recovery journal, semantic identity/grant schema, secret hashes, new resume flag or automatic replay of effects. Historical evidence required by its owner must not live only in these temporary records.

**Depends on.** ADV-CONTROL-OPS-5

**Spec edit (apply as a step of this entry).** OPS-1 must declare these conservative OPERATION-RETRY semantics; set that unit to impl/done only after these gates. OPERATION-EFFECTS-LAW remains separately owned/spec-planned.

Entries sharing composition/operation.rs or PROP-073 run serially: OPS-4 → OPS-5 → OPS-6 → OPS-7 → OPS-8.
