# Glossary — Cycle D2 (`vibevm-jsonslug-integration-2026-12`)

- **`family.db`**: Authoritative `jsonslug` SQLite database storing Worktree Family metadata (`schema`, `next_id`, `nodes`, `pending`) for one Git repository under `<git_common_dir>/vwt/`.
- **Shadow `family.json`**: Best-effort atomic JSON projection of `family.db` written beside it with `"_projection": {"engine":"jsonslug", ...}` so humans and external agents can inspect it without `jsonslug`.
- **`vwt syncdb` / `vibe wt syncdb`**: Explicit command reconciling `family.db` against live `git worktree list --porcelain -z` and immediately flushing shadow `family.json`.
- **`workspace.db`**: Per-user `jsonslug` SQLite database under the private Vibe TUI store directory replacing `dir_meta_cache.json` for live multi-process directory/project metadata sharing and `FTS5` search.
- **`DirectMode`**: `jsonslug` client mode opening SQLite WAL directly without spawning a detached daemon (used in restricted sandboxes and isolated test suites).
- **`evict_db`**: Fenced `jsonslug` daemon RPC closing open SQLite handles and running bounded `wal_checkpoint(TRUNCATE)` for a DB path before worktree/repository deletion on Windows.
