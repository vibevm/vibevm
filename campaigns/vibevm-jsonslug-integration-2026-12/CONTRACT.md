# Frozen Contract (Post-Gate F Revised) — Cycle D2: `vibevm-jsonslug-integration-2026-12`

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **VibeSDD Change:** `chg-e5638cf4da759ad2cecd087d9fa73c15`
- **Spec Anchor:** `PROP-074#JSONSLUG-INTEGRATION` / `PROP-074#JSONSLUG-INTEGRATION-SPEC`
- **Baseline Pin:** `8bc85bde792b1e22c314c227f1d94edb3689ed7a` (`8bc85bde7`)
- **Gate F Review:** [audit/raw/gate-f-review.md](audit/raw/gate-f-review.md) (all 8 numbered revisions incorporated)

## 1. Crate Boundaries & Hard Invariants

1. **`crates/jsonslug` remains 100% standalone:** ZERO dependencies (direct, transitive, or dev) on any `vibe-*` crate (`cargo tree --locked -p jsonslug --edges all` MUST NOT match `(^|[^[:alnum:]_])vibe-`).
2. **Line budget:** Every added or modified `.rs` file (including untracked new `.rs` files) MUST be strictly `< 600` physical lines (`wc -l < 600`).
3. **Frozen files:** `crates/vibe-cli/src/main.rs` (594 lines) and `crates/vibe-cli/src/commands/vvm/bundle.rs` (600 lines) MUST remain byte-identical to `8bc85bde7`.
4. **Lockfile ownership:** `D2-02` owns the `Cargo.lock` delta adding `vibe-wt -> jsonslug`; `D2-04` owns the `Cargo.lock` delta adding `vibe-cli -> jsonslug`. All verification commands after lockfile regeneration pass `--locked`.
5. **No ambient env in library code:** Only `crates/vibe-wt/src/env.rs` (already in `conform.toml` `env_roots`) and existing CLI composition roots may read `JSONSLUG_MODE` / `JSONSLUG_RUNTIME_DIR`.

## 2. `crates/jsonslug` Generic Primitives (Wave 1 — `D2-01`)

All additions are strictly domain-neutral (no Git, worktree, or TUI knowledge):

1. **`Durability` enum & opener (`C4`):**
   - `pub enum Durability { Normal, Full }` (re-exported at crate root `jsonslug::Durability`).
   - `Store::open_with_durability(path: &Path, durability: Durability) -> Result<Self>` sets `PRAGMA synchronous=FULL` (`2`) when `Durability::Full`, `PRAGMA synchronous=NORMAL` (`1`) when `Durability::Normal`. Existing `Store::open` delegates to `Durability::Normal`.
   - `Store::synchronous_mode(&self) -> Result<i64>` queries `PRAGMA synchronous` on `self.conn` directly so callers and witnesses inspect the actual opened handle.
2. **Genuinely non-creating existing-only read-only open (`H1` / Gate F #4):**
   - `Store::open_existing(path: &Path) -> Result<Option<Self>>`:
     - Validates existing ancestors, private immediate parent, target file, and any existing `-wal`/`-shm`/`-journal` sidecars WITHOUT creating any missing directory, file, or scratch copy inside the DB parent!
     - Returns `Ok(None)` when the immediate parent or DB file does not exist (`NotFound`), while still refusing unsafe links/permissions/foreign schemas.
     - Handles clean checkpointed WAL DBs with absent sidecars (including on unprivileged read-only `0500`/`0400` parents/files) without creating `-wal`/`-shm` or writing into the DB parent (using SQLite `immutable=1` URI ONLY when `-wal` and `-shm` are verified absent and opening normal `SQLITE_OPEN_READ_ONLY` fails due to read-only directory/file; when `-wal` is present, opens normal `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NOFOLLOW` so committed WAL frames remain visible!).
     - Validates `schema_version == "1"` and schema signature without persistent PRAGMAs or `BEGIN IMMEDIATE`.
3. **Single-snapshot read & read-only metadata accessors (`C2` / Gate F #5/#6):**
   - `Store::snapshot(&self) -> Result<(u64, serde_json::Value)>` reads `(revision, document)` in ONE read transaction.
   - `Store::has_init_marker(&self, marker_key: &str) -> Result<bool>` reads `_meta["init:<marker_key>"]` read-only, distinguishing pristine-unmarked (`rev == 0`, marker absent) vs marked vs non-pristine-unmarked (`rev > 0`, marker absent).
   - `Store::projection_revision(&self) -> Result<Option<u64>>` reads persisted `_meta["projection_rev"]` so callers report the **true** last successfully published shadow revision (never the attempted revision on `Conflict`/`Failed`!).
4. **Atomic one-time bootstrap (`H3` / Gate F #5):**
   - `pub enum InitOutcome { Initialized { revision: u64 }, AlreadyInitialized { revision: u64 } }` (re-exported at crate root).
   - `Store::initialize_once(&mut self, bytes: &[u8], specs: &[CollectionSpec], marker_key: &str) -> Result<InitOutcome>` opens `BEGIN IMMEDIATE`, validates non-empty `marker_key`, checks `_meta["init:<marker_key>"]`: if present returns `AlreadyInitialized { revision }`; otherwise requires engine revision `0` (refusing non-pristine foreign state), atomically applies `doc` + all `specs` via `apply(&tx, &value, specs, Some(0))`, stores `init:<marker_key> = "1"`, commits, and returns `Initialized { revision }`.
   - Also harden `open.rs` concurrent first-open race when two processes open a brand-new empty DB simultaneously (bounded `SQLITE_BUSY` retry on initial schema creation so neither process treats a half-initialized file as corrupt!).
5. **Read-only search convenience:**
   - `Store::search(&self, collection: &str, text: &str, limit: usize) -> Result<Vec<serde_json::Value>>` delegates to punctuation-safe literal FTS5 search (`query::search`) directly on an open (including `open_existing`) `Store`.
6. **Genuinely non-creating daemon eviction helper (`H8` / Gate F #4):**
   - `jsonslug::daemon::evict_if_running(opts: &Options, db: &Path) -> Result<bool>` reads `daemon.json` via a non-creating helper in `daemon/state.rs` (NEVER creating `opts.runtime_dir` or spawning a daemon!); returns `Ok(false)` if `runtime_dir`/`daemon.json` is absent or connection is refused; sends authenticated `Operation::Evict` directly over `client::connect` when a live leader answers and returns `Ok(true)`.
7. **Windows canonical disk path normalization (Gate F #6):**
   - Normalize supported Windows verbatim local disk prefixes (`\\?\C:\...` → `C:\...`) in `platform/mod.rs` while continuing to reject UNC (`\\?\UNC\...`) and arbitrary device paths.

## 3. `vibe-wt::family::FamilyStore` on `jsonslug` (Wave 2 — `D2-02`)

1. **Private sibling storage layout (`H1` / `H2`):**
   - Authoritative DB: `<git_common_dir>/vwt/family-store/family.db` (`Durability::Full`, created with strict `0700`/private-DACL by `jsonslug`; never `chmod`s `.git/` or `vwt/`).
   - Sibling shadow JSON: `<git_common_dir>/vwt/family-store/family.json` (`Store::project(rev, "family.json", false)`).
   - Legacy `<git_common_dir>/vwt/family.json` stays untouched as immutable read-only backup upon migration.
2. **Collection specs (`family_specs()`):**
   - `nodes`: `index_paths = ["git_id", "parent_id", "branch", "path"]`, `fts_paths = ["branch", "path", "id"]`.
   - `pending`: `index_paths = ["node_id", "parent_id", "kind", "phase", "expected_path", "expected_branch"]`, `fts_paths = []`.
3. **Domain revision vs Engine revision, bootstrap states, & CAS serialization (`C2` / `C3` / Gate F #5):**
   - Preserve exact schema v1 `FamilyDocument` (`schema`, `revision`, `prev_sha256`, `next_id`, `nodes`, `pending`) with `#[serde(deny_unknown_fields)]`, `FamilyDocument::default()`, and `doc.validate()`.
   - Distinguish four DB states via `open_existing` + `has_init_marker("vwt_family_v1")`:
     1. **Absent** (no `family-store/family.db`): `read()` falls back to legacy `<common>/vwt/family.json` if present, else `FamilyDocument::default()`.
     2. **Pristine-unmarked** (engine `rev == 0`, marker absent — e.g. crash between `Store::open` and `initialize_once`): treated as uninitialized, eligible for atomic legacy migration or genesis.
     3. **Marked** (`has_init_marker("vwt_family_v1") == true`): authoritative `FamilyDocument` lives in `family-store/family.db`.
     4. **Non-pristine-unmarked / foreign** (`rev > 0` without marker, or foreign schema): fail closed with error; NEVER reset!
   - `FamilyStore::change` runs under `<git_common_dir>/vwt/family.lock` (so callbacks inspecting Git/time are serialized and never blindly replayed!) AND opens `family-store/family.db` with `Durability::Full`, ensures one-time legacy migration (or genesis when no legacy file exists) before applying the edit, reads `(engine_rev, value)` via `Store::snapshot()`, deserializes `FamilyDocument`, runs `edit(&mut doc)` + `doc.validate()`, returns unchanged on no-op (preserving virtual rev-0/no-op semantics without persisting rev 0!), increments domain `doc.revision` (`checked_add(1)`) + deterministic `prev_sha256` of previous unmarked logical JSON, commits via `Store::write_json(&next_bytes, &specs, Some(engine_rev))`, and runs best-effort non-forced `Store::project(new_engine_rev, "family.json", false)` (projection error NEVER rolls back SQLite). Direct-only mutation semantics regardless of env (`C3`).
4. **Public API compatibility & new methods:**
   - Preserve `FamilyStore::new(&Path) -> Self` (non-creating), `FamilyStore::read(&self) -> WtResult<FamilyDocument>` (strictly non-creating read-only!), and all free functions in `vibe_wt::family::*`.
   - Add: `db_path(&self) -> PathBuf`, `shadow_path(&self) -> PathBuf`, `is_initialized(&self) -> WtResult<bool>`, `read_shadow(&self) -> WtResult<FamilyDocument>` (validates duplicate keys + `_projection` envelope fields `engine == "jsonslug"`, `source == "family.db"`, `read_only == true`, `revision: u64` before stripping ONLY `_projection` and strictly decoding `FamilyDocument`), `flush_shadow(&self) -> WtResult<ShadowFlushReport>` (returning `{ engine_revision, projection_status, projection_revision: Option<u64>, journal_mode }`), `search_nodes(&self, query: &str, limit: usize) -> WtResult<Vec<FamilyNode>>`, and `evict_if_running(&self, opts: &jsonslug::daemon::Options) -> WtResult<bool>`.
5. **Ordinary removal branch-OID CAS hardening (`C1` / `H7` / Gate F #3):**
   - Return `source_oid: Option<String>` from `git/integration.rs`'s `IntegrationCheck` (evaluated on the unambiguous local `refs/heads/<branch>` ref).
   - In `ops_remove.rs` (extracting helper `ops_remove/branch_delete.rs` to keep `ops_remove.rs < 600`), recheck checkout occupancy (checked-out-elsewhere protection) and delete the branch via `git update-ref -d refs/heads/<branch> <expected_oid>` with that exact proven OID! If proof OID is absent, occupancy changed, or CAS fails, retain branch and report error — NEVER fall back to name-only `git branch -D` without `--force-delete`.
   - Do NOT call `evict_db` on ordinary linked-worktree `remove`/`prune`/`merge` (`H8`).
6. **Host fixture & lockfile alignment (Gate F #1):**
   - Update `crates/vibe-cli/tests/cli_wt_family.rs` to assert authoritative `FamilyStore` state (keeping dry-run no-`.git/vwt` check intact), update `crates/vibe-wt/tests/wtf_dirty_transfer.rs` absence check to cover `family-store/family.{db,json}` too, and commit the `vibe-wt -> jsonslug` `Cargo.lock` update.

## 4. First-Command Initialization, Read-Only Overlay, & `vwt syncdb` (Wave 3a — `D2-03`)

1. **Read-only live inventory overlay vs mutating reconciliation (Gate F #2):**
   - Factor `family/reconcile.rs` into:
     - `overlay_live_inventory(doc: &FamilyDocument, inventory: &[GitWorktreeEntry]) -> FamilyDocument`: pure, side-effect-free live Git view used for `ops_remove/prune.rs` `--dry-run` preview and read-only `cli/family.rs` fallback (NEVER creates DB/lock/shadow and NEVER marks live `PendingOp`s as `Partial`!).
     - `register_added_worktree(store: &FamilyStore, added_path: &Path) -> WtResult<FamilyDocument>`: targeted post-add registration for ordinary `vwt switch -c` that registers the newly added checkout with the next monotonic `wtN` + rainbow slot while preserving unrelated in-flight `PendingOp` phases untouched!
     - `reconcile(store: &FamilyStore) -> WtResult<FamilyDocument>`: explicit full recovery reconciliation (used by `syncdb`, `remove`, `merge`, `switch --child`).
2. **First-command initialization (`family/init.rs`):**
   - `ensure_initialized(repo: &RepoContext) -> WtResult<InitReport>` (`{ initialized, migrated, revision }`): fast no-op when `is_initialized()? == true`; atomic legacy migration if legacy `family.json` exists; otherwise seeds from complete `git worktree list --porcelain -z` (primary = `wt0`/slot 0, linked checkouts = `wt1..wtN`) + best-effort shadow flush.
   - Hooked cleanly on validated repo-scoped verbs (`switch`, ordinary `switch -c` + post-add `register_added_worktree`, `list`, `df`, `doctor`, `for-each`, `family`, `merge`, `remove`, `prune` non-dry-run, `step`, `eval`, `hooks`, `trash`, `syncdb`).
   - Strictly EXCLUDED (ZERO DB/lock/shadow creation): `--help`, `--version`, parse errors, `shell-init`, `shell`, `statusline`, `recover`, `approvals`, hidden `internal ...`, and `--dry-run` previews (`prune --dry-run`!).
   - Read-only degradation: distinguish genuine read-only/EACCES/EROFS from security/symlink/corruption errors (never mask `Invalid`/symlink/corrupt DB!); on confirmed read-only inspection (`list`, `df`, `family` display), warn on stderr and render live Git overlay; on mutating verbs (`switch`, `remove`, `merge`, `syncdb`), fail closed.
3. **`vwt syncdb` (`vibe wt syncdb` / `vibe worktree syncdb`, Gate F #6):**
   - `WtCommand::Syncdb(SyncDbArgs)` in `crates/vibe-wt/src/cli/mod.rs` (reusing global `--json`, no `--force`, no `--no-flush`), dispatched via `cli/dispatch.rs` → `cli/syncdb.rs`. Runs `ensure_initialized` ONCE (not twice via general hook!) → full `reconcile` → synchronous non-forced `flush_shadow()`.
   - `--json` fields: `ok`, `db_path`, `shadow_path`, `initialized`, `migrated`, `revision_before` (domain), `revision_after` (domain), `changed` (reconciliation delta), `nodes`, `pending`, `partial_op_ids`, `journal_mode`, `projection_status`, `projection_revision` (true persisted `Option<u64>` from `Store::projection_revision()`, `null` if never published!), `error`.
   - Exit `0` when reconciled and shadow published/current; exit `1` on operational failure or shadow conflict/failure (while DB stays committed and external shadow bytes remain untouched!).
4. **`WtEnv` isolation:**
   - Capture optional `JSONSLUG_MODE` / `JSONSLUG_RUNTIME_DIR` ONLY in `crates/vibe-wt/src/env.rs`; `WtEnv::empty()` stays direct/local with zero daemon spawn.

## 5. `vibe-cli` Shared `DirMetaCache` on `workspace.db` (Wave 3b — `D2-04`)

1. **Private storage layout & lockfile:**
   - Add `jsonslug.workspace = true` to `crates/vibe-cli/Cargo.toml` and update `Cargo.lock` (`vibe-cli -> jsonslug` edge only).
   - Authoritative DB: `<tui_store_root>/workspace-db/workspace.db` (`Durability::Normal`, SQLite WAL shared live across concurrent `vibe tree` / `vibe files` / `vwt` processes).
   - Sibling shadow: `<tui_store_root>/workspace-db/dir_meta_cache.json` (`Store::project(rev, "dir_meta_cache.json", false)`).
   - Legacy `<tui_store_root>/dir_meta_cache.json` remains untouched as backup; keep legacy `DirMetaCache::load/save` intact for `vfs3_tests.rs` compatibility while production `workspace_tui/mod.rs` switches startup/shutdown away from overwriting the legacy file!
2. **Schema, eviction, & per-key delta merging (`workspace_db.rs`):**
   - Logical JSON: `{ "schema": 2, "entries": { "<canonical_key>": { ...DirMeta..., "basename": "...", "project_name": "...", "last_seen_order": u64 } } }` with `CollectionSpec { name: "entries", index_paths: ["git_common_dir", "family_id", "vibe_coord", "probed_at_unix_ms"], fts_paths: ["basename", "path", "project_name", "worktree_branch", "family_id"] }`.
   - Hard capacity **10 000 entries** and **32 MiB** serialized budget with deterministic oldest-`last_seen_order` then key eviction inside the CAS write transaction.
   - Atomic one-time import from legacy schema-1 array via `Store::initialize_once(..., "vibe_workspace_v2")`.
   - Per-key delta upsert (`upsert_batch`) reads `(rev, doc)` via `Store::snapshot()`, merges ONLY changed keys (preventing two open windows from clobbering each other's disjoint keys!), enforces caps, commits with `Some(rev)` CAS, and retries conflicts cleanly.
   - Read-only `search_entries(db_path: &Path, query: &str, limit: usize) -> Vec<DirMeta>` via `Store::open_existing` + `Store::search("entries", ...)` (never creates DB; returns empty on absent/error).
3. **Non-blocking background worker (`workspace_worker.rs`, Gate F #7):**
   - Dedicated background thread started ONLY by production `run_with_entry` (NEVER by `WorkspaceApp::new` — unit tests verify zero workspace DB workers, zero DB opens, zero daemon spawns!).
   - Separates outgoing local probe deltas from incoming remote DB deltas (zero write-back echo loop!), bounded coalescing mailbox, periodic ~250ms revision polling (zero revision churn on passive polling!), rate-limited best-effort shadow projection, and ≤250ms bounded shutdown outside the terminal loop.
   - ZERO `Store::open`, SQLite calls, or blocking waits on draw/key/tick/drop!

## 6. `F1` Search Everywhere Hybrid `FTS5` & Host Parity (Wave 4 — `D2-05`)

1. **Separate latest-only FTS search worker (`search_fts.rs`, Gate F #7):**
   - Dedicated read-only latest-only background search worker (independent of `workspace_worker.rs`'s writer queue!), triggered for queries with ≥3 Unicode scalars containing ≥1 alphanumeric (~40ms debounce), tagged with `(palette_session, query, scope, inventory_gen, active_common_dir)` so stale or post-close/reopen replies are strictly discarded!
   - Empty, 1–2 Unicode scalars, and punctuation-only queries stay 100% synchronous in-memory fuzzy (zero DB traffic).
   - Queries `workspace-db/workspace.db` via `workspace_db::search_entries` (cap 50) AND existing-only known repo `family-store/family.db` via `FamilyStore::search_nodes` (cap 50 — NEVER creates missing DBs!).
   - Exposes `family_id` on `worktrees/mod.rs` checkout snapshots and includes `family_id` as a searchable alias on `WT` items in `search_worktrees.rs`.
   - Merges candidates with strict precedence: **live `ProbeOwner` inventory > committed `family.db` > `workspace.db`**, deduplicating within category (`(common_dir, path)` for WT, `path` for DIR), suppressing removed active-repo checkouts so deleted worktrees NEVER resurrect, and never reclassifying stale workspace rows as live inventory.
   - Re-scores merged candidates through existing `search_everywhere.rs` subsequence DP (preserving exact UTF-8 highlights and infix/subsequence matches like `wlk` → `wal-locks`, `all` → `smallest`), keeping valid FTS-only matches as lower-priority supplemental hits, and falling back cleanly when DB is absent/unavailable/stalled.
2. **Host `vibe wt syncdb` & `vibe worktree syncdb` parity:**
   - Verified via `crates/vibe-cli/tests/cli_wt_syncdb.rs` checking `vibe wt syncdb --json`, `vibe worktree syncdb --json`, first-command init on `vibe wt switch -c`, and zero writes on `--help`/`--version`.
