# Cycle D2: VibeVM Integration of `jsonslug`

Change ID: `chg-e5638cf4da759ad2cecd087d9fa73c15`
Campaign: `campaigns/vibevm-jsonslug-integration-2026-12`
Contract: `campaigns/vibevm-jsonslug-integration-2026-12/CONTRACT.md`

## Intent

1. Integrate `jsonslug` (SQLite WAL + JSONB + FTS5 + `jaq` + atomic shadow `.json` projection) across VibeVM's Worktree Family (`vibe-wt`) and Workspace TUI (`vibe tree` / `vibe files` / `vibe wt`).
2. Back Worktree Family persistence (`family.db` + shadow `family.json`) with `jsonslug::Store` direct ACID transactions (`PendingOp` two-phase recovery) and provide `vibe wt syncdb` / `vwt syncdb` recovery.
3. Add FTS5-backed hybrid worktree, file, and directory search (`F1` / Search Everywhere) and `DirMetaCache` in Workspace TUI without mutating uninitialized repositories.
