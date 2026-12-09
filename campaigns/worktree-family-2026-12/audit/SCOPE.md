# Mode 1 Scope — `worktree-family-2026-12`

## In Scope (Cycle A)
- `crates/vibe-wt`:
  - Concurrent, versioned family store under `<git_common_dir>/vwt/family.json` + `family.lock` with self-healing reconciliation against `git worktree list`.
  - Parent→child worktree creation (`SwitchOptions`: `child`, `no_stash`, `parent` resolution) and read-only parent dirty working-tree transfer (staged, unstaged, untracked non-ignored) without touching parent worktree/index/`refs/stash`.
  - Family-aware default merge target in `ops_merge.rs` (living family parent branch when `--target` omitted) and family-aware parent removal guard (`--reparent` vs `--recursive`) in `ops_remove.rs`.
  - Agent/grep-friendly `WtCommand::Family` (`tree`, `parent`, `children`, `siblings`, `root`, `lineage`, `reparent`, `--plain`, `--flat`, `--format pairs|tsv|json`).
  - Zero new Cargo dependencies if avoidable; `#![deny(unsafe_code)]`; must pass both default and `--no-default-features` and `x86_64-pc-windows-gnu` cross-check.
- `crates/vibe-cli`:
  - Surface `vibe wt family` / `vibe worktree family` (automatically via flattened `vibe_wt::WtCommand`, plus `mcp_inventory` & parity coverage).
  - Support `--child` / `+child` (or `+wt/child`) and `--no-stash` in `commands/agent/launch/worktree_mods.rs`, `commands/wt/agent.rs`, and family-parent default merge target in `worktree_exit.rs`!
- Specs & docs:
  - `vibevm/vibespecs/common/PROP-074-user-project.xml` (`#WORKTREE-FAMILY` anchor), `specmap.json`, campaign receipts & VibeSDD change.

## Explicitly Out of Scope (Deferred to Cycles B & C)
- `vibe tree` UI modes (`+full` / `+zen` / `+simple`), `DirMetaCache` TUI store, `FileManagerWidget` / `vibe files` (Cycle B).
- Two-pane `Worktrees` tab, Brick Grid, Squarified Treemap Mosaic, `PROP-037` color heuristics, `F1` Search Everywhere `WT`/`DIR` providers (Cycle C).
- Pushing to `origin/main` or updating `~/git/system-vibevm` (explicit owner approval required).
