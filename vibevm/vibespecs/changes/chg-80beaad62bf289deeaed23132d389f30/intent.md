# Intent — Cycle C (`vibe-tree-worktrees-2026-12`)

Complete Phase 3 (Cycle C) of the owner-ratified Master Vision (`vibe-tree-worktrees-files-vision.md`) on top of completed Cycles A (`worktree-family-2026-12`) and B (`vibe-files-and-shell-2026-12`):

1. **Dual-Pane `[2] Worktrees` Tab:**
   - Left pane with three live-switchable views (`List`/`Tree`, `Flat Brick Grid`, `Squarified Treemap Mosaic` with `Enter` drill-down, `Backspace` climb-up, parent-colored breadcrumb, and zoom-level color heuristic re-evaluation so clusters with `K <= 8` receive 8 distinct base hues), plus `Auto` view policy.
   - Live toolbar pills & EN/RU hotkeys (`v`, `h`, `c`, `z`, `[`/`]`, `n`, `m`, `d`, `a`, `p`/`Enter`, `F`, `Tab`) synced bidirectionally with `[7] Prefs -> Worktrees` and persisted in unified Settings.
   - Right pane embedding `FileManagerWidget(SinglePane)` synced to the highlighted worktree, collapsible via `z`, with `F` opening DualPane `[3] Files` comparing the highlighted worktree against its family parent (or primary worktree).
   - Guarded worktree actions (`create`/`child`, `merge`, `remove` via `DangerModal` respecting all `vibe-wt` and Worktree Family invariants, foreground `agent` launch) working identically across List, Bricks, and Treemap.
2. **Cross-Tab Navigation:**
   - `F1` / Double-Shift Search Everywhere: `WT` (branches, worktrees, family IDs with worktree rainbow accent; `Enter` → `[2] Worktrees`, `Alt+Enter` → switch active project in `[1] Tree`) and `DIR` (`DirMetaCache` Vibe projects & directories → `[3] Files`) providers + Worktrees/Zen quick actions.
   - Clickable rainbow active-worktree badge in `chrome.rs` / `[1] Tree` (`Alt+W` / click → `FocusWorktree`) + return breadcrumb `← [2] Worktrees`.
   - Worktree markers and direct jumps to `[2] Worktrees` / `[3] Files` from `[4] Repos` and `[6] Contribute`.
3. **`+wtui` Transition:**
   - Upgrade `vibe agent <agent> +wtui` (and interactive picker default when `default_mode != simple`) to launch `WorkspaceApp(Worktrees, Zen)` in clean selection mode returning the chosen worktree path, while preserving `+simple` / `default_mode = simple` routing to the lightweight `vibe-wt` picker and non-TTY safety.
