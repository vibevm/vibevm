# Frozen Architectural Contract (Post-Gate F) — Cycle D1 (`jsonslug-2026-12`)

- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE`
- **VibeSDD Change:** `chg-c7d087fa709baad5e0e1049952adba33`
- **Baseline Pin:** `3cf76c1b26a2f917bde280d48fcdbb0f012d774f` (`JSL-00`)

## 1. Crate Boundaries, Dependencies & Workspace Governance (`JSL-01`)
1. `crates/jsonslug` is a **standalone-ready** crate with **ZERO dependencies on any `vibe-*` crate** (including `dev-dependencies`; use explicit temp roots, never `vibe-test-support`). It may depend on `specmark.workspace = true` (`core-ai-native-specmark`, non-`vibe` proc-macro) for `specmap` compliance.
2. Workspace dependencies pinned in `Cargo.toml`:
   - `jsonslug = { path = "crates/jsonslug", version = "1.0.15" }`
   - `rusqlite = { version = "=0.40.2", features = ["bundled", "modern_sqlite", "serde_json"] }` (bundles SQLite 3.53.2 with `JSONB` + `FTS5`)
   - `jaq-core = "=3.1.2"`, `jaq-std = "=3.0.4"`, `jaq-json = "=2.0.3"`
   - Reuse existing workspace crates (`serde`, `serde_json`, `thiserror`, `clap`, `sha2`, `getrandom`, `tempfile`, `libc`, `windows-sys` with explicit Windows security/file/threading/job features in `crates/jsonslug/Cargo.toml`). Implement RFC 2104 HMAC-SHA256 and hex encoding/decoding directly over `sha2` (no unpinned external `hmac`/`hex` deps needed).
   - Add `"crates/jsonslug"` to both `workspace.members` and `workspace.default-members`. Do **NOT** specify `[lints] workspace = true`.
3. Governance (`conform.toml`):
   - Enroll `"jsonslug"` in `rust.gated` (with public seam doctests & error REQ edges; `specmap.toml` automatically gates `crates/*` with zero orphans when every module carries `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE")`).
   - Enroll `"crates/jsonslug/src/main.rs"` in `env_roots` in Wave 3 when CLI env parsing is added; pass resolved options explicitly into library/daemon modules.
   - Zero production `.unwrap()`, audited fn-level `#[specmark::spec(deviates = ...)]` ONLY on tiny Unix `setsid` / Windows ACL/job FFI sites, and every `.rs` file strictly `< 600` physical lines.

## 2. SQLite Storage Engine & Safe Open (`JSL-01`)
1. **Schema v1 (`store/schema_v1.sql`):**
   - `_meta(key TEXT PRIMARY KEY, val TEXT NOT NULL) STRICT, WITHOUT ROWID` (`schema_version='1'`, `revision='0'` canonical decimal `u64`, `created_at_ms`, `updated_at_ms`, optional `projection_rev`, `projection_sha256`, `projection_error`, `init_marker`).
   - `_root(slot INTEGER PRIMARY KEY CHECK(slot=0), doc BLOB NOT NULL CHECK(json_valid(doc,8) AND json_type(doc)='object')) STRICT`.
   - `_collections(name TEXT PRIMARY KEY CHECK(length(name)>0 AND name<>'_projection'), index_paths TEXT NOT NULL, fts_paths TEXT NOT NULL) STRICT, WITHOUT ROWID`.
   - `_items(id INTEGER PRIMARY KEY, collection TEXT NOT NULL REFERENCES _collections(name), item_key TEXT NOT NULL, doc BLOB NOT NULL CHECK(json_valid(doc,8)), rev BLOB NOT NULL CHECK(length(rev)=8), updated_at_ms INTEGER NOT NULL, UNIQUE(collection,item_key)) STRICT`.
   - `_idx(collection TEXT NOT NULL, field TEXT NOT NULL, kind INTEGER NOT NULL, v ANY NOT NULL, item_key TEXT NOT NULL, PRIMARY KEY(collection,field,kind,v,item_key), FOREIGN KEY(collection,item_key) REFERENCES _items(collection,item_key) ON DELETE CASCADE) STRICT, WITHOUT ROWID` + `CREATE INDEX _idx_by_item ON _idx(collection,item_key,field)`.
   - `CREATE VIRTUAL TABLE _fts USING fts5(body, tokenize='unicode61')` (rowid = `_items.id`).
2. **Path Safety, Schema Gate & Journal Mode:**
   - Reject URI/special names, NUL, relative paths, symlinks/reparse points on parent/DB/sidecars (`-wal`/`-shm`/`-journal`), and non-regular files before calling `Connection::open_with_flags` (`SQLITE_OPEN_READ_WRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_NO_FOLLOW`, no `OPEN_URI`). Reject foreign/newer-schema DBs without modifying them.
   - Configure `busy_timeout=5000`, `foreign_keys=ON`, `temp_store=MEMORY`, `synchronous=NORMAL`, `journal_mode=WAL` (reading returned mode and probing write/read); fall back to `journal_mode=DELETE` ONLY on confirmed WAL/shm-unsupported capability errors (never on `BUSY`/`LOCKED`/permissions/corruption).
3. **Atomic Transactions & `u64` CAS:**
   - All mutations execute in `BEGIN IMMEDIATE`, check optional `expected_rev` (even on no-ops!), commit `_root`, `_items`, `_idx`, `_fts`, and `_meta.revision` (`checked_add(1)`, rejecting `u64::MAX` overflow!) atomically in ONE transaction, and return `{ revision, changed }`.
   - `import_json(source_path, collection_specs)` performs one-time strict duplicate-key-rejecting import checked via `_meta.init_marker` (never `db.exists()`), leaving source file untouched on error.

## 3. Two-Layer `jq` + `jaq` Engine & Shadow JSON Projection (`JSL-02`)
1. **Parsed AST Fast SQL Layer (`query/`):**
   - Recognizes exact grammar: path reads (`.`, `.col`, `.col["k"]`, `.col.k.a.b`), `.col | length`, `.col | keys`, indexed `.col[] | select(.field OP lit)` (`==`, `!=`, `<`, `>`, `contains`, `startswith`), atomic `set`/`patch`/`del`, and literal `FTS5` `search(collection, query, limit)`.
   - Enforce result count and byte caps on ALL SQL read/select/search paths (`M2`) and expose chosen `ExecutionPlan` (`SqlPoint`, `SqlCollection`, `SqlIndex`, `SqlFts`, `JaqEval`).
   - Type-tagged `_idx` (`0=null/missing, 1=false, 2=true, 3=i64, 4=UTF-8 string`) guarantees `"42"` never equals `42`, `true` never equals `1`, and missing vs null matches `jaq` semantics; out-of-domain values defer cleanly to `jaq`.
   - Literal `FTS5` search rejects NUL/overlong inputs, quotes every whitespace-delimited term (`"..."` with `"` doubled) joined by ` AND `; empty/punctuation-only returns empty with zero syntax errors.
2. **Bounded Killable `jaq` Engine (`eval/`):**
   - Full `jaq-core 3.1` + `jaq-std 3.0` + `jaq-json 2.0` with zero ambient FS/module/env access.
   - Strict quotas: max filter size (64 KiB), max nesting depth (128), max input snapshot (16 MiB), max returned values (4,096), max output bytes (8 MiB), wall-clock deadline (default 2s, configurable), bounded helper memory cap (Unix `RLIMIT_AS`/`RLIMIT_DATA` where supported; Windows Job Object memory + kill-on-close).
   - **Strict isolation invariant (`H8`):** Arbitrary `jaq` evaluation executes ONLY inside a killable isolated helper subprocess (`jsonslug __eval-worker` — zero DB handles, zero daemon token, killed and reaped on timeout/quota/disconnect!). If no isolated helper binary is configured/available, return explicit `JsonslugError::BoundedEvalUnavailable` rather than running unbounded in-process `jaq` (while all SQL fast-path operations continue working normally!).
   - `eval_write(filter, expected_rev)` reads one consistent snapshot, runs `jaq` outside DB locks, requires **exactly one** valid JSON object output, diffs against collection schema, and commits via `BEGIN IMMEDIATE` CAS checking `snapshot_rev` AND `expected_rev`.
3. **Best-Effort Atomic Shadow JSON Projection (`projection/`):**
   - Shadow path MUST be explicitly authorized by the caller as a verified sibling filename in the same trusted directory as the DB (never trusting DB metadata to escape dir, never colliding with `.db`/`-wal`/`-shm`/`-journal`/locks, no symlinks/reparse points).
   - Assembles `{ ...root, "<col>": { "<k>": <doc>, ... }, "_projection": { "engine": "jsonslug", "source": "<db_basename>", "revision": R, "read_only": true } }`.
   - Serializes ALL publishers across processes (daemon + direct) under a short publication lock/transaction verifying `current_rev == R && projection_rev <= R` held across atomic same-dir temp-file replace (preventing rev 49 from ever overwriting rev 50!).
   - Tracks `projection_sha256`; refuses overwriting an unowned pre-existing file or externally edited mirror unless caller explicitly passes `force_shadow = true`.
   - Projection failure NEVER rolls back committed SQLite writes; returns `(committed_revision, ProjectionStatus)`.

## 4. Cross-OS Detached Single-Leader Daemon, Bidirectional Auth IPC & CLI (`JSL-03`)
1. **Single-Leader Per-User Multiplexer (`daemon/`):**
   - Canonical private `runtime_dir` (`0700` Unix / user-only private DACL Windows from first visible byte), double-checked `spawn.lock` (launcher-only, close-on-exec / non-inheritable!) + non-unlinked `daemon.lock` (leader-only; contender exits `0` cleanly on `WouldBlock`).
   - Detached spawn: Unix `setsid()` in audited `pre_exec`; Windows `CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW`; `stdin/stdout/stderr = Stdio::null()`.
   - Sibling binary discovery: `current_exe().with_file_name("jsonslug[.exe]")` → optional explicit pinned path → validated absolute PATH entries (rejecting relative dirs/scripts/shims/wrong-version binaries). No embedded `vibe` daemon in D1 (`main.rs` untouched!).
   - Wire protocol v1: `127.0.0.1:<ephemeral>`, `daemon.json` (`0600` / private Windows DACL, fresh 32-byte OS CSPRNG token + instance ID), 4-byte BE u32 length-prefixed UTF-8 JSON (`16 MiB` cap), **bidirectional HMAC-SHA256 challenge-response** where server proves token possession BEFORE client sends any request! Refuse permissive modes/ACLs and stale protocol/newer DB schema cleanly without fallback or respawn loops!
   - Explicit `OutcomeUnknown` on lost reply after sending a mutation (NEVER blindly replay an ambiguous write or retry via DirectMode!); optional caller `idempotency_key` deduplication.
   - LRU pool (default 32 DBs, 45s idle timer sweep) + per-DB debounced shadow flush (150 ms) + fenced `evict_db` (drains leases/projection, bounded `wal_checkpoint(TRUNCATE)` checking busy result, closes handles before ack!) + optional `--idle-exit-secs` + authenticated graceful `shutdown` (no raw PID kill in D1).
   - `DirectMode`: explicit `--direct` / `JSONSLUG_MODE=direct`, or `auto` fallback ONLY on missing usable binary or classified spawn/loopback policy denial BEFORE dispatch (NEVER on auth/ACL/protocol/conflict errors!).
2. **`jsonslug` CLI Binary (`cli/` + `main.rs`):**
   - `jsonslug --version` prints exact `jsonslug <workspace-version>` (e.g. `jsonslug 1.0.15`) WITHOUT starting a daemon!
   - Commands: `get`, `set`, `patch`, `del`, `query`, `eval [--write]`, `search`, `flush`, `import`, `status`, `daemon {start,stop,status,evict,serve}`, plus hidden `__eval-worker`.

## 5. Distribution Alongside `vibe` and `vwt` (`JSL-04` & `JSL-05`)
1. Wave 4 (`JSL-04`): Edit canonical `schemas/distribution/e1/aggregate_distribution_manifest.jtd.json` (`"jsonslug"`), run `cargo xtask codegen` + verify `cargo xtask check-codegen`; preserve exact historical 2/3/4 component sets and add exact 5-component set (`+jsonslug` ONLY on top of all 4) in `vibe-wire` + `vibe-bootstrap/tests/validation.rs`; update the three exhaustive `DistributionComponentName` matches in `vvm/{store_names,store,bundle/archive,bundle/unpacked}.rs` so `cargo check -p vibe-cli --bin vibe` stays 100% green; extract `xtask/src/dist/build/components.rs` (`build.rs < 600` lines) and wire `jsonslug` into `xtask/src/dist`.
2. Wave 5 (`JSL-05`): Extract `vvm/provenance/which.rs` (`provenance.rs < 600` lines) and wire `jsonslug` through `vvm/{builder,install,import,placer,placer_integrity,env_shim,error,provenance}`, `cli/vvm.rs`, and `tests/vvm.rs` (executing active shim `jsonslug --version`!).

## 6. Hard Engineering Invariants
- Every new/modified production & test `.rs` file strictly `< 600` physical lines (checked per wave against wave base; `crates/vibe-cli/src/main.rs` and `vvm/bundle.rs` remain byte-identical to `3cf76c1b2`).
- `crates/jsonslug` has ZERO `vibe-*` dependencies (verified by capturing `cargo tree -p jsonslug` with `set -o pipefail`).
- Actual linked `cargo build --target x86_64-pc-windows-gnu -p jsonslug --bin jsonslug` succeeds in Waves 3 & 6; Wave 6 inspects the PE header & import table of `target/x86_64-pc-windows-gnu/debug/jsonslug.exe` proving PE32+ x86-64 and zero `sqlite3.dll` import.
- `specmap` (0 suspects/orphans/unresolved), `vibe check` (0 errors), `cargo xtask check-codegen`, `fs-guard` (exit 0 + `; 0 stale)`), and `conform` (exit 0 + `0 new`) pass.
