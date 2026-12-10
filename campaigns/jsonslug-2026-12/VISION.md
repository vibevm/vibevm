# Vision — Cycle D1 (`jsonslug-2026-12`)

- **Master Vision:** `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/jsonslug-vision.md`
- **VibeSDD Change:** `chg-c7d087fa709baad5e0e1049952adba33`
- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE`

## Cycle D1 Scope
Build `crates/jsonslug` (standalone-ready Rust library with ZERO dependencies on `vibe-*` crates) + standalone binary `jsonslug`, shipped in VibeVM's distribution pipeline alongside `vibe` and `vwt`:
1. SQLite 3 (`rusqlite 0.40.2`, bundled + FTS5 + JSONB, WAL + automatic DELETE fallback, `_meta`/`_root`/`_collections`/`_items`/`_idx`/`_fts`, monotonic `revision` CAS).
2. Two-layer `jq` engine: $O(\log N)$ SQL-compiled fast path (collection paths, indexed `select`, atomic `set`/`patch`/`del`, `FTS5` search) + full `jq` via `jaq` (`jaq-core`, `jaq-std`, `jaq-json`) with bounded step/output budgets.
3. Best-effort atomic shadow `.json` projection (debounced in daemon mode + immediate flush flag, never rolling back committed SQLite writes on projection I/O failure).
4. Cross-OS detached single-leader per-user multiplexing daemon (Linux/macOS `setsid`, Windows `CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW`, double-checked `spawn.lock` + non-unlinked `daemon.lock`, `0600` loopback bearer IPC, LRU idle DB eviction + explicit `evict`, automatic crash recovery, and `DirectMode` SQLite WAL sandbox fallback).
5. `jsonslug` CLI binary + distribution integration (`vibe-wire`, `vibe-bootstrap`, `vvm` shims/bundle/builder).
*(Cycle D2 will integrate `jsonslug` into `vibe-wt` FamilyStore + `vwt syncdb` + `DirMetaCache` + `F1` FTS5 search once D1 is green.)*
