# Glossary — Cycle D1 (`jsonslug-2026-12`)

- **`jsonslug`:** Standalone-ready Rust crate (`crates/jsonslug`) and companion CLI binary (`jsonslug`) providing a `jq`-native JSON store backed by SQLite 3 (WAL + JSONB + `_idx` + `FTS5`) with best-effort atomic shadow `.json` projection and a cross-OS detached per-user leader daemon.
- **Collection:** A named top-level JSON object map (e.g. `nodes`, `dir_meta`) stored row-per-key in `_items(collection, item_key, doc JSONB, rev, updated_at_ms)` with optional indexed paths in `_idx` and optional `FTS5` text columns in `_fts`.
- **Fast SQL Path:** Direct SQL compilation of common jq expressions (`.col["k"]`, `.col.k.field`, `.col[] | select(.field == "v")`, single-row `set`/`patch`/`del`, `FTS5` search) avoiding full-document serialization.
- **`jaq` Path:** Full Turing-complete `jq` evaluation via `jaq-core`/`jaq-std`/`jaq-json` with bounded execution limits for arbitrary read queries and transactional `--write` evaluations.
- **Shadow JSON Projection:** Best-effort read-only `*.json` file atomically updated (`tmp -> rename`) from the SQLite database for compatibility with external agents and tools (`_projection` metadata marker).
- **Single-Leader Multiplexing Daemon:** At most one detached per-user `jsonslug daemon serve` process per `--runtime-dir` managing an LRU pool of open SQLite WAL connections, debounced shadow JSON projections, `spawn.lock` + non-unlinked `daemon.lock` leader election, and `DirectMode` fallback when IPC/spawning is unavailable.
