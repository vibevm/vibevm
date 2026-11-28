# ADV-CONTROL-OPS-4

Planned at commit `9d8428d07`; revised for scoped operation history on 2026-11-28. Paths and symbols, not historical line numbers, locate the work.

**Outcome.** `vibe --json --operation-id <ID> ...` exclusively reserves that ID under the pinned settings home before command work, records running then the observed finished/failed/stopped exit and redacted shared-layer output even after pipes close; duplicate IDs never overwrite or execute. Without --json it refuses with exit 2. This is invocation history, not proof of complete effects or permission to repeat them.

**Write.** `crates/vibe-cli/src/composition/operation.rs`, `crates/vibe-cli/src/composition.rs`, `crates/vibe-cli/src/output/sink.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/tests/cli_operation_record.rs`, `vibevm/vibespecs/common/PROP-073-source-decisions-and-operation-effects.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_operation_record && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe final_write_failure_preserves_unknown_outcome`

**Test.** Six integration tests in cli_operation_record.rs: closed-pipe outcome, no-json refusal, app-resume flag separation/redaction, existing-ID preservation, concurrent-ID exclusion and capture redaction. One binary unit test in composition/operation.rs, final_write_failure_preserves_unknown_outcome, covers deterministic final-write failure. Seven cases total; no fixed summary grep.

**Read first.**
- crates/vibe-cli/src/main.rs: main worker join, run parse_invocation, Kit early return, select_installed_destination and promote_user_config_env.
- crates/vibe-cli/src/cli.rs; crates/vibe-cli/src/cli/app.rs: Resume's existing `--operation` and `--set`.
- crates/vibe-cli/src/output/sink.rs and tests/cli_operation_client_exit.rs (OPS-3).
- crates/vibe-wire/src/generated/operation_record/mod.rs (OPS-1).
- crates/vibe-safefs/src/project.rs: Project::try_lock and LockGuard; crates/vibe-core/src/settings.rs; vibe_publish::git_publish::redact_credentials.
- tools/cargo-test-ran.sh. Missing predecessor-generated files are supplied by the declared dependencies, not invented as current implementation.

**Steps.**
1. Add the global `operation_id: Option<String>` / `--operation-id ID` field. Keep its clap ID distinct from app resume's `operation`; enforce --json manually after parsing, not with global clap requires. IDs have 1–64 ASCII alphanumeric, '-' or '_' bytes.
2. Add composition/operation.rs and declare it in composition.rs. Pin record_home() through OnceLock before any user-config env promotion, on every invocation including those without an ID. Resolve an absolute canonical home and cwd, refusing an unavailable/unresolvable scope rather than storing an empty cwd. Records use home/operations/ID.json. Capture machine/pid/start once from LeaseHolder::current; invoked_by is the explicit flag, not an extra env read.
3. Before testing whether the JSON record exists, take a nonblocking OS lock for this home+ID and hold it through final publication. Reuse vibe_safefs::Project::open(home).try_lock with a fixed safe name such as `operation-ID.lock` (under home/.vibe); retain the LockGuard in active state with path/record. Never unlink these lock files: unlinking can split lock identity. A contended lock gives operation_running/2. Fail closed on lock I/O. Under the guard, an existing record gives operation_id_exists/2 in this entry, without modifying it; OPS-6 later replaces only that decision with validated historical replay. No check-then-write window, stale-lock deletion or PID-based lock stealing.
4. Store argv after the executable, redacting URL credentials and hiding values in both `--set NAME=VALUE` and `--set=NAME=VALUE`; malformed forms hide the whole value rather than leaking it. Never persist raw argv, secret digests or a new intention fingerprint. In memory retain sensitive supplied values only for capture scrubbing; do not serialize this list. Record canonical cwd/home, but do not call argv/cwd a semantic target/base/grant identity.
5. Add sink capture with poison-tolerant mutex, documents and error. Capture valid JSON independently of whether the stream write succeeds. Before storing, recursively scrub string values and object keys for supplied secret values and URL credentials; scrub invoked_by and other free text too. If a supplied value is empty, too short or cannot be scrubbed reliably without ambiguity, omit captured payloads conservatively rather than claiming complete replay. Do not echo raw parse failures. The live command's output contract is unchanged; only persisted history is scrubbed. Redacted documents are historical projections, not byte-identical stdout.
6. begin runs immediately after parse_invocation, before Kit or any command dispatch. Write Running atomically using a private NamedTempFile in the destination directory and rename, under the guard, before effects; initial persistence failure refuses operation_record_unwritable/1. Set ACTIVE and start capture only after successful publication. Terminal finish runs after the main worker joins, recording panic as failed/101, 0 as finished, 130 as stopped, other exits as failed; keep the actual invocation exit. If terminal publication fails, leave the prior Running record intact, issue a best-effort redacted operation_record_finalize_failed warning, release the guard, and do not claim a terminal outcome was saved. Subsequent queries/retries treat this as unresolved even if the command itself returned 0. These are atomic publications, not a power-loss durability or transactional-effect guarantee.
7. Implement seven isolated tests. Closed-pipe install checks typed record, canonical scope, pid/machine, timestamps and captured success. No-json exits 2 before creating operations storage. App resume retains its own --operation, masks hunter2 and preserves the current resume_mismatch/2 behavior. Existing ID retains exact bytes and creates no lifecycle effect. A deterministic held-guard barrier proves a second process is refused before command work, then a later duplicate cannot overwrite the first record. Capture tests inject URL credentials and both --set spellings into nested strings/keys/error and assert no plaintext in bytes. Final-write failure uses a deterministic local unit seam in operation.rs (not permissions-dependent chmod), proving the original Running record remains and no success is fabricated. No sleeps as concurrency oracle.
8. Self-verify with cargo-test-ran.sh for cli_app_continuation, cli_app_resume_modes, cli_app_import_continuation, cli_app_common_dependencies, cli_app_common_maintenance_resume, cli_app_project_continuation and cli_app_source_evidence; then cargo fmt/clippy for vibe-cli. Keep each edited Rust source <=600 lines; if operation.rs needs splitting, stop and amend the declared Write surface before adding files.

**Decisions already made.**
- Exclusive ID ownership starts here, not after a release that can duplicate effects. Retain only active guard/in-memory capture plus the single existing record; no second journal or daemon.
- Recorded terminal state describes the invocation exit. Failed/stopped may include partial effects; Running/lost means effects unknown. Client disconnect is not cancellation (bounded shared-output guarantee from OPS-3).
- Captured documents cover only the shared sink; direct println output and progress are not promised. Do not silently broaden OPS-3 or claim full transcript replay.
- Ordinary commands without --operation-id retain existing behavior. Missing settings root is refused only for recorded operations; pinning itself must not make unrecorded commands fail.

**Not in this entry.** No query CLI, automatic retry, semantic exactly-once, pruning, new mutation authorization or rewriting existing migration/recovery owners. No unsafe promise that holding an invocation lock makes different IDs or different homes mutually exclusive.

**Depends on.** ADV-CONTROL-OPS-1, ADV-CONTROL-OPS-2, ADV-CONTROL-OPS-3

**Spec edit (apply as a step of this entry).** OPS-1 creates reconciled OPERATION-RECORD-WRITE wording; set that unit alone from spec/plan to impl/done once these tests pass. Do not mark OPERATION-EFFECTS-LAW implemented by invocation recording.

Entries sharing a source or PROP-073 run serially. This is a planning brief; commands above are future implementation gates.
