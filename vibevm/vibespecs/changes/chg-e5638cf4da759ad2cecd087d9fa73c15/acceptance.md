# Acceptance — `chg-e5638cf4da759ad2cecd087d9fa73c15`

1. `vibe-wt` persists Worktree Family state through `jsonslug::Store` (`family.db` WAL + atomic shadow `family.json`), recovers interrupted operations, and exposes `vibe wt syncdb` / `vwt syncdb` with isolated CLI parity tests (`cli_wt_syncdb.rs`).
2. Read-only invocations (`wt --version`, `vibe tree`, `F1` search) never create unsolicited `.git/vibe-wt/` family state.
3. Workspace TUI hybrid search (`search_fts.rs`, `search_worktrees.rs`, `search_everywhere.rs`) indexes and ranks worktrees and directories through `jsonslug` FTS5 with full unit and integration witnesses (`campaigns/vibevm-jsonslug-integration-2026-12/VERIFICATION-REPORT.md`).
