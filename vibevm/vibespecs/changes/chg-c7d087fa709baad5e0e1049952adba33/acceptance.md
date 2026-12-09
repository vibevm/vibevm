# Acceptance — Cycle D1 (`jsonslug-core-and-daemon`)

- `crates/jsonslug` has zero dependencies on any `vibe-*` crate, passes unit + multi-process concurrency stress tests (20+ concurrent library/CLI callers proving single leader election, zero spawn storms, zero lost updates, crash recovery, idle eviction, and `DirectMode` fallback), and compiles cleanly on Linux and `x86_64-pc-windows-gnu`.
- Fast SQL-compiled paths execute against `_items`/`_idx`/`_fts` without whole-document rewrites; arbitrary `jaq` read and `--write` programs work cleanly with bounded execution limits.
- Best-effort atomic shadow `.json` projection stays readable and valid across concurrent writes and never rolls back SQLite commits when the projection path is unwritable.
- `jsonslug` CLI binary is built, tested live, and packaged in VibeVM's distribution pipeline alongside `vibe` and `vwt`.
- `PROP-074#JSONSLUG-ENGINE` promoted to `impl/done`, `specmap` (0 suspects/orphans/unresolved), `vibe check` (0 errors), `fs-guard` (0 stale), `conform` (0 new), and every `src/**` file `< 600` lines.
