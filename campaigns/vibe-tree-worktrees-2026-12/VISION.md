# Vision — Cycle C (`vibe-tree-worktrees-2026-12`)

- **Master Vision:** `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/vibe-tree-worktrees-files-vision.md`
- **VibeSDD Change:** `chg-80beaad62bf289deeaed23132d389f30`
- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES`
- **Completed Predecessors on `main`:**
  - Cycle A (`worktree-family-2026-12`): `41599e273` (`FamilyStore`, `vwt family`, dirty transfer, parent-default merge, non-leaf remove guard)
  - Cycle B (`vibe-files-and-shell-2026-12`): `bf016579e` (7-tab `WorkspaceApp`, `Full`/`Zen`/`Simple`, `PROP-037` 7-palette rainbow+OKLCH+monochrome, `DirMetaCache` + `AsyncDirProber`, `FileManagerWidget` `SinglePane` + `DualPane`, `[3] Files` / `vibe files`)

## Cycle C Scope

1. **Dual-pane `[2] Worktrees` tab (`workspace_tui/worktrees/**`):**
   - Left pane with 3 switchable views (`List`/`Tree` with family hierarchy + collapse/expand, `Flat Brick Grid` with 2D arrow navigation & list-action parity, `Squarified Treemap Mosaic` with `1 + descendants` or optional disk-bytes weight, `Enter` drill-down with parent-colored breadcrumb, `Backspace` climb-up, and zoom-level color heuristic re-evaluation).
   - Live toolbar pills & EN/RU hotkeys (`v`, `h`, `c`, `z`, `[`/`]`, `n`, `m`, `d`, `a`, `p`/`Enter`, `F`, `Tab`) bidirectionally synced with `[7] Prefs -> Worktrees`.
   - Right pane embedding `FileManagerWidget(SinglePane)` synced to the highlighted worktree, collapsible via `z`, with `F` opening `[3] Files` DualPane comparing the highlighted worktree against its family parent (or primary worktree).
   - Guarded worktree actions (`create`/`child`, `merge`, `remove` with `DangerModal` + full `vibe-wt` & family safety checks, foreground `agent` launch) uniform across List, Bricks, and Treemap.
2. **Cross-tab navigation:**
   - `F1` / Double-Shift Search Everywhere: `WT` (branches, paths, family IDs in worktree accent; `Enter` → `[2] Worktrees`, `Alt+Enter` → switch active project in `[1] Tree`) and `DIR` (`DirMetaCache` projects/dirs → `[3] Files`) + Worktrees/Zen actions.
   - Clickable rainbow active-worktree badge in `chrome.rs` / `[1] Tree` (`Alt+W` / click → `FocusWorktree`) + return breadcrumb `← [2] Worktrees`.
   - `[4] Repos` and `[6] Contribute` worktree badges and direct jumps to `[2] Worktrees` / `[3] Files`.
3. **`+wtui` Zen selection:**
   - Default `+wtui` on `vibe agent <agent> +wtui` launches `WorkspaceApp(Worktrees, Zen)` in worktree-selection mode and returns the selected worktree path cleanly before launching the agent, while `+simple` / `default_mode = simple` stays on `vibe-wt`'s lightweight picker.
