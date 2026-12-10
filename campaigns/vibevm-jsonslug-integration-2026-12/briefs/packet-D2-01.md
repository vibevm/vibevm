##subagent-quiet-clause

# Mode 3 Worker Packet — Wave 1 (`D2-01`): `crates/jsonslug` Generic Primitives

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **Entry:** `D2-01`
- **Branch:** `d2/D2-01` (branched from `8bc85bde7`)
- **Worktree:** `/data/orca/workspaces/vibevm/vibevm-builder-6`
- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE`

## Standing Rules (Bind This Task)
1. **Zero `vibe-*` dependencies** inside `crates/jsonslug` (direct, transitive, or dev). Keep all additions 100% domain-neutral (no Git, worktree, or TUI concepts).
2. **Strict `< 600` physical lines** (`wc -l < 600`) on EVERY added or modified `.rs` file.
3. **Zero AI/tool attribution** in commit messages, code, or comments (`Co-authored-by` forbidden). Do NOT run `git push`.
4. **No `unsafe` code** (`#![deny(unsafe_code)]` is active) and no `.unwrap()`/`.expect()` in domain library paths (`conform.toml`). No `std::env::var*` outside `crates/jsonslug/src/main.rs`.
5. **Commit locally** as one clean Conventional Commit on `d2/D2-01` once ALL mandatory gates pass.

## Allowed Read Area
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/CONTRACT.md` (§§1–2)
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/entries/D2-01.md`
- `crates/jsonslug/**` (all files inside `crates/jsonslug`)

## Allowed Write Area (EXACT — Do NOT edit files outside this list!)
- `crates/jsonslug/src/lib.rs`
- `crates/jsonslug/src/platform/mod.rs`
- `crates/jsonslug/src/store/mod.rs`
- `crates/jsonslug/src/store/open.rs`
- `crates/jsonslug/src/store/transaction.rs`
- `crates/jsonslug/src/store/import.rs`
- `crates/jsonslug/src/query/mod.rs`
- `crates/jsonslug/src/daemon/mod.rs`
- `crates/jsonslug/src/daemon/client.rs`
- `crates/jsonslug/src/daemon/state.rs`
- `crates/jsonslug/tests/d2_primitives.rs` (new)

## Exact Implementation Specification

1. **`Durability` & `Store::open_with_durability` + `Store::synchronous_mode` (`store/mod.rs`, `store/open.rs`, `lib.rs`):**
   - Define `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Durability { Normal, Full }` and re-export `pub use store::{Durability, InitOutcome, JournalCapability, Store};` in `lib.rs`.
   - Add `Store::open_with_durability(path: &Path, durability: Durability) -> Result<Self>` (and keep `Store::open` delegating to `Durability::Normal` and `Store::open_with_capability` keeping backward compatibility with `Durability::Normal`).
   - When `Durability::Full`, set `PRAGMA synchronous=FULL;` on the opened connection; when `Durability::Normal`, set `PRAGMA synchronous=NORMAL;`.
   - Add `pub fn synchronous_mode(&self) -> Result<i64>` querying `PRAGMA synchronous` on `self.conn` directly (returns `2` for `FULL`, `1` for `NORMAL`).
   - Harden concurrent first-open in `store/open.rs`: when two threads/processes open a brand-new empty DB simultaneously, handle transient `SQLITE_BUSY` / schema-in-flight during `open` cleanly with bounded backoff retry so neither treats a half-initialized file as `Error::Schema`.

2. **Genuinely non-creating `Store::open_existing` & Windows verbatim-disk normalization (`platform/mod.rs`, `store/open.rs`):**
   - In `platform/mod.rs`:
     - Normalize supported Windows verbatim local disk prefixes (`\\?\C:\...` → `C:\...` — i.e., `Component::Prefix` with `Prefix::VerbatimDisk(drive)`) cleanly while continuing to reject `Prefix::VerbatimUNC`, `Prefix::UNC`, `Prefix::DeviceNS`, and `Prefix::Verbatim`.
     - Add a genuinely non-creating validator (e.g. `pub(crate) fn existing_database(path: &Path) -> Result<Option<bool>>` or `Result<bool>` returning `Ok(false)` when parent or DB file does not exist `NotFound`) that checks existing ancestors, private immediate parent, target file, and any existing `-wal`/`-shm`/`-journal` sidecars WITHOUT calling `create_dir`, WITHOUT opening/creating missing files, and WITHOUT writing any scratch copy into the DB parent! Refuse unsafe symlinks/permissions/non-regular files with an error (never collapse security errors to `Ok(None)`!).
   - In `store/open.rs`:
     - Implement `pub fn open_existing(path: &Path) -> Result<Option<Self>>`:
       - Calls `platform::existing_database(path)?` — returns `Ok(None)` if parent dir or DB file does not exist (ZERO files/dirs created!).
       - Opens the existing DB read-only with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NOFOLLOW` (plus `busy_timeout(5000)` and `PRAGMA trusted_schema=OFF;`, NO `BEGIN IMMEDIATE`, NO persistent PRAGMAs!).
       - Special case for clean checkpointed DBs under unprivileged read-only directories (`0500`/`0400`): if `-wal` and `-shm` are verified absent (`NotFound`), AND reading `sqlite_schema` / opening normal `SQLITE_OPEN_READ_ONLY` fails with SQLite `READONLY` / `CANTOPEN` (because WAL journal header makes SQLite try creating `-shm`), open with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NOFOLLOW | SQLITE_OPEN_URI` and `?immutable=1` (strictly ONLY when `-wal` and `-shm` do NOT exist!). When `-wal` DOES exist, NEVER use `immutable=1` — use normal `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NOFOLLOW` so committed WAL frames from a live writer remain visible!
       - Validate `initialized(&conn, false)?` (exact schema signature + `schema_version == "1"` + readable `revision`). Reject foreign or uninitialized empty DB files appropriately (note: a 0-byte empty file created by a crashed opener before schema commit is NOT initialized; return `Err(Error::Schema)` or distinguish cleanly — wait: if `len == 0` return `Ok(None)` or `Err(Error::Schema)`? Contract says: `Store::open` commits rev-0 `{}` before `initialize_once`; an initialized engine rev-0 DB returns `Ok(Some(store))` where `store.revision()? == 0` and `store.has_init_marker(k)? == false`, while a corrupt/foreign DB returns `Err(Error::Schema)`!).

3. **Single-snapshot read & read-only metadata helpers (`store/transaction.rs`, `store/mod.rs`):**
   - `pub fn snapshot(&self) -> Result<(u64, serde_json::Value)>`: single read transaction (`unchecked_transaction()`) reading `meta::revision(&tx)?` AND `document(&tx, &items::specs(&tx)?)?` together.
   - `pub fn has_init_marker(&self, marker_key: &str) -> Result<bool>`: validates non-empty `marker_key` (rejects empty/NUL), checks `meta::get(&self.conn, &format!("init:{marker_key}"))?.is_some()`.
   - `pub fn projection_revision(&self) -> Result<Option<u64>>`: reads `meta::get(&self.conn, "projection_rev")?` and parses `u64` (returns `Ok(None)` when absent).

4. **Atomic one-time bootstrap `Store::initialize_once` (`store/import.rs`, `store/mod.rs`):**
   - Define `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum InitOutcome { Initialized { revision: u64 }, AlreadyInitialized { revision: u64 } }`.
   - Implement `pub fn initialize_once(&mut self, bytes: &[u8], specs: &[CollectionSpec], marker_key: &str) -> Result<InitOutcome>`:
     - Validate non-empty `marker_key` (no NUL/whitespace/control).
     - Parse `bytes` strictly via `import::parse(bytes)?` BEFORE starting the write transaction (or inside).
     - Start `TransactionBehavior::Immediate`.
     - Check `meta::get(&tx, &format!("init:{marker_key}"))?`: if `Some(_)`, return `Ok(InitOutcome::AlreadyInitialized { revision: meta::revision(&tx)? })` immediately without mutating anything!
     - Otherwise require pristine engine `revision == 0` via `super::transaction::apply(&tx, &value, specs, Some(0))?`, set `meta::set(&tx, &format!("init:{marker_key}"), "1")?`, commit, and return `Ok(InitOutcome::Initialized { revision: res.revision })`!

5. **Read-only search convenience (`query/mod.rs`):**
   - Add `pub fn search(&self, collection: &str, text: &str, limit: usize) -> Result<Vec<serde_json::Value>>` on `Store`: executes the existing literal-quoted FTS5 search (`query::search` helper) cleanly on `self` (works on BOTH read-write and `open_existing` read-only handles!), rejecting NUL / >4096-byte queries and returning `Ok(vec![])` for empty/punctuation-only queries.

6. **Genuinely non-creating `daemon::evict_if_running` (`daemon/state.rs`, `daemon/client.rs`, `daemon/mod.rs`):**
   - In `daemon/state.rs`: add a genuinely non-creating `pub(super) fn read_existing(runtime_dir: &Path) -> Result<Option<State>>` that validates existing ancestors/parent/file WITHOUT creating `runtime_dir` or `daemon.json`, returning `Ok(None)` when `runtime_dir` or `daemon.json` does not exist!
   - In `daemon/client.rs` (and re-exported in `daemon/mod.rs` as `pub use client::{evict_if_running, execute};`):
     - `pub fn evict_if_running(o: &Options, db: &Path) -> Result<bool>`:
       - Calls `state::read_existing(&o.runtime_dir)?`; if `None`, returns `Ok(false)` immediately (ZERO dirs/files created, ZERO daemon spawned!).
       - Calls `connect(&state)?`; if `None` (connection refused / stale state), returns `Ok(false)`.
       - Sends authenticated `Request::new(db.to_path_buf(), Operation::Evict)` over that socket and validates `Reply::result()?`, returning `Ok(true)`.

## Mandatory Witnesses (`crates/jsonslug/tests/d2_primitives.rs`)
Write focused tests prefixed `d2_prim_` proving:
1. `d2_prim_durability_full_and_normal`: `Store::open_with_durability(..., Durability::Full).synchronous_mode()? == 2`, `Normal` == `1`.
2. `d2_prim_open_existing_noncreating_and_readonly`: missing parent/DB returns `Ok(None)` without creating any directory/file; clean checkpointed DB under writable AND unprivileged `0500`/`0400` read-only parent opens cleanly with identical directory entries (zero sidecars/scratch files created); live concurrent WAL writer's committed rows are visible via `open_existing`; unsafe symlink and foreign SQLite DB are refused.
3. `d2_prim_snapshot_marker_and_projection_rev`: `snapshot()` returns consistent `(rev, doc)`, `has_init_marker` distinguishes pristine-unmarked vs marked, and `projection_revision()` returns `None` before publish, `Some(1)` after publish, and stays `Some(1)` after an edited-shadow `Conflict` on rev 2!
4. `d2_prim_initialize_once_concurrent_race`: multi-thread barrier racing fresh `Store::open` + `initialize_once` with 2 `CollectionSpec`s (`nodes` + `pending`) yields exactly 1 `Initialized` and N-1 `AlreadyInitialized`, with winner's indexes + FTS5 intact.
5. `d2_prim_store_search_on_readonly_handle`: `Store::search("nodes", "feat/a-b", 10)` works on an `open_existing` read-only handle, returns empty on punctuation-only `"---"`, and errors on NUL byte.
6. `d2_prim_evict_if_running_no_spawn_and_live`: returns `Ok(false)` when `runtime_dir` does not exist (and asserts `!runtime_dir.exists()` afterwards!), and returns `Ok(true)` against an isolated spawned daemon (shutting down the daemon cleanly afterwards).

## Mandatory Verification Gates (Run ALL Before Committing)
```bash
set -euo pipefail
FILES=(
  crates/jsonslug/src/lib.rs
  crates/jsonslug/src/platform/mod.rs
  crates/jsonslug/src/store/mod.rs
  crates/jsonslug/src/store/open.rs
  crates/jsonslug/src/store/transaction.rs
  crates/jsonslug/src/store/import.rs
  crates/jsonslug/src/query/mod.rs
  crates/jsonslug/src/daemon/mod.rs
  crates/jsonslug/src/daemon/client.rs
  crates/jsonslug/src/daemon/state.rs
  crates/jsonslug/tests/d2_primitives.rs
)
rustfmt --edition 2024 --check "${FILES[@]}"
for f in "${FILES[@]}"; do
  n=$(wc -l < "$f")
  echo "$f: $n"
  if [ "$n" -ge 600 ]; then echo "LINE CAP EXCEEDED: $f ($n)"; exit 1; fi
done
TMPDIR=/tmp cargo test --locked -p jsonslug --test d2_primitives d2_prim_
TMPDIR=/tmp cargo test --locked -p jsonslug
TREE=$(cargo tree --locked -p jsonslug --edges all)
if grep -E '(^|[^[:alnum:]_])vibe-' <<<"$TREE"; then exit 1; else rc=$?; [ "$rc" -eq 1 ] || exit "$rc"; fi
CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
cargo build --locked --target x86_64-pc-windows-gnu -p jsonslug --bin jsonslug
FG=$(cargo xtask fs-guard check)
printf '%s\n' "$FG"
grep -E '^fs-guard: ok.*; 0 stale\)$' <<<"$FG"
cargo xtask conform check
```

When all gates pass, stage ONLY files in the Allowed Write Area, commit locally on `d2/D2-01` (Conventional Commit, zero AI attribution, NO push), and report exact commit hash, per-file line counts, and gate results.

Placement: this machine (local), the user named it.
