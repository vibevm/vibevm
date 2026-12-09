# Intent — Cycle D1 (`jsonslug-core-and-daemon`)

Build `crates/jsonslug` (standalone-ready Rust library with zero `vibe-*` dependencies) and companion CLI binary `jsonslug` shipped alongside `vibe` and `vwt`:
1. SQLite 3 (`rusqlite` bundled, WAL + DELETE fallback, JSONB, `_idx` dynamic secondary indexes, `FTS5`, monotonic `revision` CAS).
2. Two-layer `jq` engine: fast SQL-compiled hot path for collection paths, indexed `select(...)`, atomic single-row `set`/`patch`/`del`, and `FTS5` search + full `jq` via `jaq` (`jaq-core`, `jaq-std`, `jaq-json`) with bounded step/output limits.
3. Best-effort atomic shadow `.json` projection (debounced in daemon mode, immediate flush option, non-fatal on projection I/O failure).
4. Cross-OS detached single-leader per-user multiplexing daemon (Linux/macOS `setsid`, Windows `CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW`, `spawn.lock` + non-unlinked `daemon.lock`, `0600` loopback bearer IPC, idle DB closing + `evict`, automatic crash recovery, and `DirectMode` sandbox fallback).
5. `jsonslug` CLI binary + VibeVM distribution integration alongside `vibe` and `vwt`.
