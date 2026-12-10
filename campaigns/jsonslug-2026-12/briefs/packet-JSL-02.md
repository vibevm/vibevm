##subagent-quiet-clause

# Mode 3 Execution Packet — `JSL-02` (Two-Layer `jq` + `jaq` Engine & Cross-Process Ordered Best-Effort Shadow JSON Projection)

You are executing **Wave 2 (`JSL-02`)** of Cycle D1 (`jsonslug-2026-12`) on branch `jsl/JSL-02` rooted at `cb4474495a5b0ce6d9b0fc74e0b85821fb78716e`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/jsonslug-2026-12/CONTRACT.md` (Sections 3 and 6)
2. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-02.md`
3. Existing `crates/jsonslug/Cargo.toml` and `crates/jsonslug/src/**` (all tiny files from `JSL-01`)

## Permitted Write Area (Edit ONLY These Files)
- `crates/jsonslug/src/lib.rs`
- `crates/jsonslug/src/error.rs`
- `crates/jsonslug/src/store/mod.rs` (only narrow `pub(crate)` helpers if needed)
- `crates/jsonslug/src/store/meta.rs` (only narrow `pub(crate)` projection metadata helpers if needed)
- `crates/jsonslug/src/query/mod.rs` (NEW)
- `crates/jsonslug/src/query/lexer.rs` (NEW)
- `crates/jsonslug/src/query/grammar.rs` (NEW)
- `crates/jsonslug/src/query/plan.rs` (NEW)
- `crates/jsonslug/src/query/read.rs` (NEW)
- `crates/jsonslug/src/query/select.rs` (NEW)
- `crates/jsonslug/src/query/mutate.rs` (NEW)
- `crates/jsonslug/src/query/search.rs` (NEW)
- `crates/jsonslug/src/eval/mod.rs` (NEW)
- `crates/jsonslug/src/eval/compile.rs` (NEW)
- `crates/jsonslug/src/eval/run.rs` (NEW)
- `crates/jsonslug/src/eval/quotas.rs` (NEW)
- `crates/jsonslug/src/eval/worker.rs` (NEW)
- `crates/jsonslug/src/projection/mod.rs` (NEW)
- `crates/jsonslug/src/projection/assemble.rs` (NEW)
- `crates/jsonslug/src/projection/publish.rs` (NEW)
- `crates/jsonslug/src/projection/status.rs` (NEW)
- `crates/jsonslug/tests/jsl2_query_and_jaq.rs` (NEW)
- `crates/jsonslug/tests/jsl2_projection.rs` (NEW)

## Detailed Deliverables
1. **Parsed AST Fast SQL Layer (`crates/jsonslug/src/query/**`):**
   - Implement lexer + parser (`lexer.rs`, `grammar.rs`) recognizing the exact fast-path grammar from `CONTRACT.md` §3:
     - Path reads: `.`, `.col`, `.col["k"]`, `.col.k.a.b`
     - Collection summaries: `.col | length`, `.col | keys`
     - Indexed filters: `.col[] | select(.field OP lit)` (`==`, `!=`, `<`, `>`, `contains`, `startswith`)
     - Atomic mutations: `set(path, json)`, `patch(path, json_object)`, `del(path)`
     - Literal `FTS5` search: `search(collection, query, limit)`
   - Zero untrusted string interpolation into SQL! Bind all values/keys; enforce result-count and serialized-byte caps on ALL SQL read/select/search paths (`M2`), and expose chosen `ExecutionPlan` (`SqlPoint`, `SqlCollection`, `SqlIndex`, `SqlFts`, `JaqEval`) in query results!
   - Use type-tagged `_idx(kind, v)` (`0=null/missing`, `1=false`, `2=true`, `3=i64`, `4=UTF-8 string`) so `"42"` NEVER equals `42`, `true` NEVER equals `1`, missing vs null matches `jaq` semantics, and out-of-domain / wide `u64 > i64::MAX` / floating-point edge values defer cleanly to `jaq` (`H9`)!
   - Literal `FTS5` search (`search.rs`): reject embedded NUL or overlong inputs, split on whitespace, quote every term as `"` + doubled quotes + `"` joined by ` AND ` (`M1`), return empty on empty/punctuation-only inputs without parser errors, and verify `EXPLAIN QUERY PLAN` for BOTH point and indexed lookups (`M2`)!
2. **Bounded Killable `jaq` Engine (`crates/jsonslug/src/eval/**`):**
   - Full `jaq-core 3.1.2` + `jaq-std 3.0.4` + `jaq-json 2.0.3` with zero ambient filesystem/module/env access.
   - Strict quotas (`quotas.rs`): max filter size (64 KiB), max nesting depth (128), max input snapshot (16 MiB), max returned values (4,096), max serialized output bytes (8 MiB), wall-clock deadline (default 2s, configurable), and helper memory limit hooks (Unix `RLIMIT_AS`/`RLIMIT_DATA` where supported; Windows Job Object memory + kill-on-close — audited `#[specmark::spec(deviates = ...)]` if using tiny FFI).
   - **Strict `H8` isolation:**
     - Provide `run_eval_worker_stdio(...)` (`worker.rs` — length-framed stdin/stdout worker protocol ready for `jsonslug __eval-worker` in Wave 3) AND `EvalRunner::Subprocess(PathBuf)` spawning/killing/reaping the isolated helper subprocess (zero DB handles, zero daemon token)!
     - When no isolated helper binary is configured/available (`EvalRunner::Unavailable`), return explicit `JsonslugError::BoundedEvalUnavailable` for arbitrary `jaq` filters (keeping ALL fast SQL paths working normally!) — do NOT run arbitrary user filters unbounded in-process as fallback!
     - Expose an internal `pub(crate)` / test-only direct evaluator ONLY for differential SQL-vs-`jaq` oracle verification & `run_eval_worker_stdio` execution inside the isolated worker!
   - Transactional `eval_write(filter, expected_rev, runner)`: reads one consistent snapshot (rev + logical doc) outside writer locks, runs `jaq` via `runner`, requires **exactly one** valid finite JSON object output (rejecting zero/multiple outputs, duplicate keys, or reserved `_projection`), diffs against collection schema, and commits via `BEGIN IMMEDIATE` CAS checking `snapshot_rev` AND `expected_rev`!
3. **Cross-Process Ordered Best-Effort Shadow JSON Projection (`crates/jsonslug/src/projection/**`):**
   - Explicitly caller-authorized sibling filename in the same trusted directory as the DB (validating no symlinks/reparse points, no directory traversal, no collision with `.db`/`-wal`/`-shm`/`-journal`/locks, ignoring any foreign path injected into DB metadata `C2`!).
   - Assembles `{ ...root, "<col>": { "<k>": <doc>, ... }, "_projection": { "engine": "jsonslug", "source": "<db_basename>", "revision": R, "read_only": true } }` (never exposing `_projection` to normal reads/writes!).
   - Cross-process ordering (`H5`): serialize final compare + atomic same-dir temp replace under a short publication lock/transaction verifying `current_data_rev == R && projection_rev <= R` **held across the atomic rename**, then update `_meta.projection_rev` and `_meta.projection_sha256` without bumping data `revision` — proving rev 49 can NEVER overwrite rev 50 even across separate processes!
   - Ownership & conflict protection (`H10`): track `projection_sha256`; if destination already exists and is either unmarked (unowned legacy file) or externally edited (digest mismatch with `projection_sha256`), preserve the conflicting bytes and return a conflict status/error unless caller passes `force_shadow = true`!
   - Non-fatal error isolation: projection failure (e.g. unwritable dir / conflict) NEVER rolls back committed SQLite writes; records sanitized error in `ProjectionStatus`!
4. Keep `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");` on every new file and clean doctests on public types/functions as required by `conform` (`0 new`).

## Hard Constraints
- Every added/modified `.rs` file (including `tests/*.rs`) MUST be strictly **`< 600` physical lines**.
- ZERO `vibe-*` dependencies; ZERO production `.unwrap()` / `.expect()`; ZERO `std::env` reads in `src/`.
- Zero `Co-authored-by` or AI/tool attribution. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `jsl/JSL-02`)
1. `rustfmt --edition 2024 --check` on every added/modified `.rs` file.
2. `TMPDIR=/tmp bash tools/cargo-test-ran.sh -p jsonslug jsl2_` (must run real `jsl2_` witnesses proving:
   - **H9 + M2:** differential SQL-vs-`jaq` corpus (`"42"` vs `42`, `true` vs `1`, missing vs null, wide ints `2^53±1` & `i64::MAX+1` & `u64::MAX`, `-0.0`, quoted/dot/bracket keys, merge-patch null delete), SQL result & byte caps, and `EXPLAIN QUERY PLAN` asserting index usage for BOTH point lookup AND indexed `select`;
   - **M1:** literal `FTS5` search on `feat/a-b`, `foo:bar`, `a*b`, `NOT`, `OR`, quotes, punctuation-only, Unicode, plus NUL/overlong rejection;
   - **H8:** `BoundedEvalUnavailable` when helper is absent while SQL fast path still succeeds; worker-protocol quota/output/depth limits, zero/multi output refusal on `eval_write`, CAS conflict on stale snapshot;
   - **H5 + H10 + C2:** rev 49/50 interleaving monotonicity (including cross-process/separate-connection check), unowned pre-existing file & externally edited mirror conflict preservation vs `force_shadow = true`, symlink/foreign-metadata shadow rejection, and unwritable shadow preserving committed SQLite revision).
3. `cargo test -p jsonslug` (including doctests!).
4. `CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar cargo build --target x86_64-pc-windows-gnu -p jsonslug --lib`
5. `set -euo pipefail; FG=$(cargo xtask fs-guard check); printf '%s\n' "$FG"; printf '%s\n' "$FG" | grep -E '; 0 stale\)'`
6. `cargo xtask conform check` (verify `0 new`).
7. `wc -l` on every added/modified `.rs` file (verify ALL `< 600` and report exact final line counts in your completion message!).

Commit cleanly on `jsl/JSL-02` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
