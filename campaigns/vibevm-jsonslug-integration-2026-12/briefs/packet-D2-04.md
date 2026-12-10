##subagent-quiet-clause

# Mode 3 Worker Packet — Wave 3b (`D2-04`): `vibe-cli` Shared `DirMetaCache` on Per-User `workspace.db` & Non-Blocking Background Worker

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **Entry:** `D2-04`
- **Branch:** `d2/D2-04` (branched from `f40d971c8`)
- **Worktree:** `/data/orca/workspaces/vibevm/vibevm-builder-10`
- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION`

## Standing Rules (Bind This Task)
1. **Strict `< 600` physical lines** (`wc -l < 600`) on EVERY added or modified `.rs` file! Keep `workspace_tui/mod.rs` (432) and `shell.rs` (458) lean (leaving generous headroom for Wave 4 `D2-05`!) — put all DB/worker logic in the new `tui_store/workspace_{db,worker,db_tests}.rs` modules.
2. **FROZEN FILES — NEVER TOUCH:** `crates/vibe-cli/src/main.rs` (594) and `crates/vibe-cli/src/commands/vvm/bundle.rs` (600) MUST remain byte-identical to `8bc85bde7`.
3. **Do NOT touch `crates/vibe-wt/**` or `crates/jsonslug/**`** (Wave 3a `D2-03` runs in parallel on `crates/vibe-wt`!).
4. **Zero `vibe-*` dependencies** inside `crates/jsonslug` (host → jsonslug direction only!).
5. **No `.unwrap()`/`.expect()` in domain library/TUI paths** (`conform.toml`), no raw `std::env::var*` in `workspace_tui`, no `unsafe` code, zero AI/tool attribution (`Co-authored-by` forbidden), and NO `git push`.
6. **Commit locally** as one clean Conventional Commit on `d2/D2-04` once ALL mandatory gates pass (including `--locked` after regenerating the `vibe-cli -> jsonslug` edge in `Cargo.lock`).

## Allowed Read Area
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/CONTRACT.md` (§§1, 5)
- `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/entries/D2-04.md`
- `crates/jsonslug/src/{lib.rs,store/mod.rs,store/open.rs,store/transaction.rs,store/import.rs,query/mod.rs,projection/status.rs}` (read-only)
- `crates/vibe-cli/Cargo.toml`
- `crates/vibe-cli/src/commands/workspace_tui/**`

## Allowed Write Area (EXACT — Do NOT edit files outside this list!)
- `Cargo.lock` (ONLY the regenerated `vibe-cli -> jsonslug` edge!)
- `crates/vibe-cli/Cargo.toml`
- `crates/vibe-cli/src/commands/workspace_tui/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/shell.rs`
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/tui_store.rs`
- `crates/vibe-cli/src/commands/workspace_tui/tui_store/dir_meta_cache.rs`
- `crates/vibe-cli/src/commands/workspace_tui/tui_store/workspace_db.rs` (new)
- `crates/vibe-cli/src/commands/workspace_tui/tui_store/workspace_worker.rs` (new)
- `crates/vibe-cli/src/commands/workspace_tui/tui_store/workspace_db_tests.rs` (new)

## Exact Implementation Specification

1. **Cargo Dependency (`crates/vibe-cli/Cargo.toml` & `Cargo.lock`):**
   - Add `jsonslug.workspace = true` to `[dependencies]` of `crates/vibe-cli/Cargo.toml`.
   - Regenerate `Cargo.lock` (`cargo check -p vibe-cli`), verify `git diff Cargo.lock` adds ONLY the `vibe-cli -> jsonslug` edge, and run ALL subsequent commands with `--locked`.

2. **Per-User `workspace.db` Adapter (`tui_store/workspace_db.rs`):**
   - Private storage path: `<tui_store_root>/workspace-db/workspace.db` (`Durability::Normal`, SQLite WAL — let `jsonslug` create `workspace-db/` with `0700`/private-DACL without `chmod`ing `tui/`!) + sibling shadow `<tui_store_root>/workspace-db/dir_meta_cache.json` (`Store::project(rev, "dir_meta_cache.json", false)`).
   - Expose path helpers: `workspace_db_path(root: &Path) -> PathBuf` (`root.join("workspace-db").join("workspace.db")`) and `workspace_shadow_path(root: &Path) -> PathBuf` (`root.join("workspace-db").join("dir_meta_cache.json")`).
   - Collection spec (`WORKSPACE_INIT_MARKER = "vibe_workspace_v2"`):
     - `CollectionSpec { name: "entries".into(), index_paths: vec!["git_common_dir".into(), "family_id".into(), "vibe_coord".into(), "probed_at_unix_ms".into()], fts_paths: vec!["basename".into(), "path".into(), "project_name".into(), "worktree_branch".into(), "family_id".into()] }`
   - Logical JSON document:
     - `{ "schema": 2, "next_order": <u64>, "entries": { "<key>": StoredDirMeta, ... } }`
     - `StoredDirMeta` stores all persisted `DirMeta` fields plus derived string search fields (`basename: String`, `project_name: Option<String>` derived from the `name` segment of `group/name` in `vibe_coord`, `last_seen_order: u64`). Key is a deterministic normalized path key (`path.to_string_lossy()` after normalizing verbatim disk prefix if present).
   - **Hard capacity limits (configurable for tests via `WorkspaceLimits`, defaulting to production `max_entries: 10_000`, `max_bytes: 32 * 1024 * 1024`):**
     - Inside every CAS write transaction, enforce BOTH `entries.len() <= max_entries` AND serialized JSON byte size `<= max_bytes` by deterministically evicting lowest `last_seen_order` (tie-break by key ascending) until both limits hold!
   - **Atomic one-time migration from legacy `<tui_store_root>/dir_meta_cache.json`:**
     - If `workspace.db` does NOT have `has_init_marker("vibe_workspace_v2")` yet:
       - If legacy `<tui_store_root>/dir_meta_cache.json` exists, read bounded legacy JSON (`{schema: 1, entries: [DirMeta, ...]}`), preserve entry order into `last_seen_order = 1..=N`, convert valid entries into the schema-2 `entries` map (newest duplicate wins), and commit atomically via `store.initialize_once(&bytes, &[entries_spec()], "vibe_workspace_v2")?`!
       - Never touch/delete/overwrite legacy `<tui_store_root>/dir_meta_cache.json`!
       - If legacy is absent (confirmed `NotFound`), initialize empty `{ "schema": 2, "next_order": 0, "entries": {} }` via `initialize_once`.
       - If legacy is malformed/unreadable, do NOT abort UI — initialize empty or stay volatile gracefully with a diagnostic, leaving legacy bytes untouched.
   - **Per-key delta merge (`upsert_batch`):**
     - Given a batch of `(key, DirMeta)` updates:
       1. Read `(rev, val)` in ONE snapshot via `store.snapshot()?`.
       2. Deserialize schema-2 doc; for each delta, merge ONLY that key (preserving all disjoint keys written by any other live `vibe tree` / `vibe files` process!), bump `next_order` and assign `last_seen_order`.
       3. Enforce `max_entries` & `max_bytes` deterministic eviction.
       4. Commit via `store.write_json(&bytes, &[entries_spec()], Some(rev))?`; on `JsonslugError::Conflict`, retry up to 5 times from a fresh snapshot!
   - **Read-only query helpers (used by `workspace_worker.rs` and Wave 4 `D2-05` `F1` search!):**
     - `pub fn read_if_newer(store: &Store, last_rev: u64) -> Option<(u64, Vec<DirMeta>)>`: cheap `store.revision()?` check (ZERO writes, ZERO revision churn on passive polling!); only deserializes snapshot if `rev > last_rev`.
     - `pub fn search_entries(db_path: &Path, query: &str, limit: usize) -> Vec<DirMeta>`: strictly non-creating `Store::open_existing(db_path)` + `has_init_marker` + `store.search("entries", query, limit)` deserialized to `Vec<DirMeta>` (returns `Vec::new()` if absent or on error; NEVER creates dirs/DB!).

3. **Non-Blocking Background Worker (`tui_store/workspace_worker.rs`, `tui_store.rs`, `dir_prober/mod.rs`, `mod.rs`, `shell.rs`):**
   - Keep legacy `DirMetaCache::load/save` in `tui_store/dir_meta_cache.rs` intact so `vfs3_tests.rs` continues passing 100% verbatim! Add a small helper on `DirMetaCache` (e.g. `apply_remote(&mut self, rows: Vec<DirMeta>)`) that merges remote DB entries into the in-memory hot cache WITHOUT re-enqueueing them as outgoing local writes (ZERO write-back echo loop!).
   - `WorkspaceWorker` spawns ONE dedicated background thread ONLY when explicitly started by production `WorkspaceApp::run_with_entry` (NEVER in `WorkspaceApp::new` — unit/headless tests keep `workspace_worker: None` with ZERO workspace DB workers, ZERO DB opens, and ZERO daemon spawns!).
   - Design of `WorkspaceWorker`:
     - Bounded coalescing outgoing channel/mailbox (e.g., `Mutex<HashMap<PathBuf, DirMeta>>` + `Condvar` or bounded `mpsc::sync_channel(128)` + coalescing map) so UI `enqueue_upsert(meta)` NEVER blocks even if SQLite is locked or stalled!
     - Background thread owns the long-lived `jsonslug::Store` (`workspace.db`):
       - Performs initial open/migration + publishes initial snapshot into a non-blocking latest-reply slot (`Arc<Mutex<Option<Vec<DirMeta>>>>` or `mpsc::Receiver` drained via `try_recv`).
       - Drains coalesced outgoing local deltas in batches via `upsert_batch` and rate-limits best-effort shadow projection (`store.project(rev, "dir_meta_cache.json", false)` at most every ~500ms or on clean shutdown).
       - Polls `read_if_newer(&store, last_rev)` roughly every ~250ms to pick up commits from other live `vibe tree` / `vibe files` processes (ZERO revision churn on passive polling!).
     - Clean shutdown: `shutdown_bounded(timeout: Duration)` signals atomic stop flag, wakes the worker, and waits at most `timeout` (e.g. 250ms) outside the terminal loop so exit NEVER hangs even if a DB lock is held!
   - Wiring in `workspace_tui/mod.rs`, `shell.rs`, `dir_prober/mod.rs`:
     - In `dir_prober/mod.rs::drain`: return (or pass via callback/Vec) the newly accepted `DirMeta` items so `WorkspaceApp` forwards ONLY locally accepted probe deltas to `workspace_worker.enqueue_upsert(...)`!
     - In `WorkspaceApp::probe_tick` / `shell.rs` tick: drain incoming remote snapshots from `workspace_worker.try_drain_remote()` without blocking and apply via `dir_cache.apply_remote(...)`!
     - In production `run_with_entry` (`mod.rs:286,334`): start `WorkspaceWorker::start(layout.root())` instead of synchronously calling `DirMetaCache::load` / `DirMetaCache::save` on legacy `dir_meta_cache.json` (so production NEVER overwrites the legacy backup!), and call `worker.shutdown_bounded(Duration::from_millis(250))` after terminal restoration!

## Mandatory Witnesses (`crates/vibe-cli/src/commands/workspace_tui/tui_store/workspace_db_tests.rs`)
Wire `#[cfg(test)] mod workspace_db_tests;` in `tui_store.rs` and write focused tests prefixed `d2_wsdb_` proving:
1. `d2_wsdb_legacy_array_migration_preserves_backup`: legacy schema-1 `dir_meta_cache.json` array migrates once into `workspace-db/workspace.db` preserving all entries & order, leaving legacy `dir_meta_cache.json` byte-identical, and repeat open is idempotent.
2. `d2_wsdb_two_clients_disjoint_merge_and_no_passive_churn`: two independent `WorkspaceDb` / `WorkspaceWorker` instances sharing one `workspace.db` write disjoint directory keys, BOTH observe each other's rows live without clobbering, and passive polling (`read_if_newer`) causes ZERO revision increments!
3. `d2_wsdb_eviction_enforces_entry_and_byte_caps`: deterministic eviction under BOTH a tight entry cap AND a tight byte cap retains newest entries cleanly.
4. `d2_wsdb_fts_search_and_noncreating_absent`: `search_entries` finds cached Vibe project name (`vibe-cli`) and branch (`feat/a-b`) via FTS5 on an existing `workspace.db`, and returns empty on an absent DB path without creating any directory or file.
5. `d2_wsdb_shadow_projection_and_corrupt_shadow_resilience`: shadow `workspace-db/dir_meta_cache.json` contains `_projection`, and corrupting that shadow file never breaks authoritative `workspace.db` reads.
6. `d2_wsdb_nonblocking_under_held_lock_and_clean_app_new`: holding an exclusive SQLite write lock on `workspace.db` proves `WorkspaceWorker::enqueue_upsert`, `try_drain_remote`, and `shutdown_bounded(150ms)` return promptly without blocking; and `WorkspaceApp::new` creates ZERO workspace DB workers, ZERO DB files/opens, and ZERO daemon spawns!

## Mandatory Verification Gates (Run ALL Before Committing)
```bash
set -euo pipefail
FILES=(
  crates/vibe-cli/src/commands/workspace_tui/mod.rs
  crates/vibe-cli/src/commands/workspace_tui/shell.rs
  crates/vibe-cli/src/commands/workspace_tui/dir_prober/mod.rs
  crates/vibe-cli/src/commands/workspace_tui/tui_store.rs
  crates/vibe-cli/src/commands/workspace_tui/tui_store/dir_meta_cache.rs
  crates/vibe-cli/src/commands/workspace_tui/tui_store/workspace_db.rs
  crates/vibe-cli/src/commands/workspace_tui/tui_store/workspace_worker.rs
  crates/vibe-cli/src/commands/workspace_tui/tui_store/workspace_db_tests.rs
)
rustfmt --edition 2024 --check "${FILES[@]}"
for f in "${FILES[@]}"; do
  n=$(wc -l < "$f")
  echo "$f: $n"
  if [ "$n" -ge 600 ]; then echo "LINE CAP EXCEEDED: $f ($n)"; exit 1; fi
done
TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe d2_wsdb_
TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe vfs3_
TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe workspace_tui
cargo check --locked -p vibe-cli --all-targets
CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
cargo check --locked --target x86_64-pc-windows-gnu -p vibe-cli --bin vibe
git diff --exit-code 8bc85bde7 -- crates/vibe-cli/src/main.rs crates/vibe-cli/src/commands/vvm/bundle.rs
TREE=$(cargo tree --locked -p jsonslug --edges all)
if grep -E '(^|[^[:alnum:]_])vibe-' <<<"$TREE"; then exit 1; else rc=$?; [ "$rc" -eq 1 ] || exit "$rc"; fi
FG=$(cargo xtask fs-guard check)
printf '%s\n' "$FG"
grep -E '^fs-guard: ok.*; 0 stale\)$' <<<"$FG"
cargo xtask conform check
```

When all gates pass, stage ONLY files in the Allowed Write Area, commit locally on `d2/D2-04` (Conventional Commit, zero AI attribution, NO push), and report exact commit hash, per-file line counts, and gate results.

Placement: this machine (local), the user named it.
