##subagent-quiet-clause

# Mode 1 Scout 1 — Dual-Pane `[2] Worktrees` (List, Bricks, Squarified Treemap, Embedded Files & Actions)

You are a **read-only** Process Neon Mode 1 scout for Cycle C (`vibe-tree-worktrees-2026-12`) pinned at `ba17eab3f60741dcac4631da0853fc7143792301`. Do NOT edit any product files, do NOT run `cargo build`/`cargo test`, and do NOT commit anything. Write your complete, line-cited audit report ONLY to:
`/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/audit/raw/scout-1-worktrees-views-and-actions.md`

## Files to Read (Pin Every Claim to Exact File:Line)
1. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/VISION.md`
2. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/audit/SCOPE.md`
3. `crates/vibe-cli/src/commands/workspace_tui/worktrees/mod.rs`
4. `crates/vibe-cli/src/commands/workspace_tui/file_manager/{mod.rs,pane.rs,render.rs,input.rs,ops.rs,ops_guard.rs,state.rs}`
5. `crates/vibe-cli/src/commands/workspace_tui/files_bridge.rs`
6. `crates/vibe-cli/src/commands/workspace_tui/dir_prober/{mod.rs,phase_a.rs,phase_b.rs}`
7. `crates/vibe-cli/src/commands/workspace_tui/tui_store/dir_meta_cache.rs`
8. `crates/vibe-cli/src/commands/tree/tui/theme/{mod.rs,worktree_color.rs,glyphs.rs}`
9. `crates/vibe-cli/src/commands/tree/tui/settings/ui_prefs.rs` and `crates/vibe-cli/src/commands/prefs/tui/settings.rs` and `crates/vibe-cli/src/commands/workspace_tui/settings_screen.rs`
10. `crates/vibe-cli/src/commands/workspace_tui/{mod.rs,shell.rs,mouse.rs,jobs.rs,foreground.rs,navigation.rs}`
11. `crates/vibe-wt/src/family/{mod.rs,model.rs,store.rs,reconcile.rs,render.rs}` and `crates/vibe-wt/src/{ops_switch.rs,ops_merge.rs,ops_remove.rs,ops_inspect.rs,ops_inspect/df.rs}` (read signatures & return types only)

## Audit Questions to Answer with Exact Code Citations
1. **Data Model & Live Inventory for `[2] Worktrees`:**
   - What exact data does `AsyncDirProber` (`Listing::Worktrees`, Phase A, Phase B) + `DirMetaCache` already populate per worktree path, and what is missing for rich List/Bricks/Treemap rendering (e.g., family tree edges, descendant counts, `wt_slot`, `is_primary`, `dirty_summary`, `ahead_behind`, `lock_holder_count`, `disk_saved_bytes` / disk size, `reparented_from`, `pending` / `detached` states)?
   - How should `[2] Worktrees` load the family tree without blocking the UI thread or breaking lock-free bounded `FamilyStore::read()`?
2. **Three Views & Zoom-Level Color Re-Evaluation:**
   - Exact data flow for `WorktreeViewMode::{Auto, List, Bricks, Treemap}`:
     - `List` (flat + `family_mode` tree with `├─`/`└─` and ASCII Tier 0 `|-`/`` `- ``, collapse/expand with `←`/`→`).
     - `Bricks` (2D grid card sizing across narrow/wide panes, arrow navigation `←/→/↑/↓`, exact list-action parity).
     - `Treemap` (Bruls-Huizing-van Wijk squarified layout, weight = `1 + descendant_count` and optional disk-size metric toggle, `Enter` drill-down with parent-colored breadcrumb, `Backspace` climb-up, 2D nearest-neighbor arrow navigation, and **zoom-level color heuristic re-evaluation**: when zoomed cluster has `K <= 8` visible children and `color_heuristic = true`, assign 8 distinct vivid base hues from `Palette::rainbow()` locally while keeping the breadcrumb in the parent's hue; when `K > 8` and `family_mode = true`, use parent base hue + OKLCH child shade steps via `Theme::worktree_accent`!).
   - Verify exact `Theme::worktree_accent` and `WorktreeColorPolicy` signatures so there is zero color mismatch between `Worktrees`, `Files`, and `chrome.rs`.
3. **Embedded Right-Pane `FileManagerWidget(SinglePane)`:**
   - Exact integration seam between `Worktrees` and `FileManagerWidget::new(FileManagerMode::SinglePane, ...)`!
   - How `pane` IDs in `AsyncDirProber` work today (note `pane == 0` is `Worktrees`, `pane == 1|2` is `Files` — how should embedded single-pane probe without colliding with `[3] Files`?).
   - How `Tab` toggles focus between left worktrees pane and right embedded file manager, `z` collapses/restores the right pane, `[` / `]` adjusts split percentage, and `F` expands to `[3] Files` DualPane comparing `(selected_worktree, parent_or_primary_worktree)`!
   - How `FileManagerAction` variants emitted from the embedded right pane should be routed by `WorkspaceApp`.
4. **Bidirectional Settings Sync (`Worktrees` Toolbar ↔ `[7] Prefs -> Worktrees`):**
   - Inspect how `WorkspaceApp` currently owns `color_policy`, `WorktreePrefs`, and `SettingsScreen`. What happens today when a user edits `[7] Prefs -> Worktrees` and switches to `[2] Worktrees`, or toggles `v`/`h`/`c`/`z` on `[2] Worktrees`?
   - Identify any missing `WorktreePrefs` fields (`right_pane_visible`, `split_percent`, `auto_threshold`, `treemap_metric`) and whether they belong in `ui_prefs.rs` + `prefs/tui/settings.rs` or session-only state.
5. **Worktree Lifecycle Actions Inside `[2] Worktrees` (`n` new/child, `m` merge, `d` remove, `a` agent, `p`/`Enter` open in Tree):**
   - Exact existing `jobs.rs` / `task_runner` / `DangerModal` / `ForegroundRequest` mechanisms we should reuse so Git mutations NEVER freeze the UI thread, NEVER bypass `vibe-wt` 6 safety gates or Worktree Family non-leaf guards (`--reparent` / `--recursive` choice!), and handle deleting the active worktree safely.
6. **Module Split Plan (Strict `< 450` lines per `worktrees/*.rs`, `< 600` lines everywhere else):**
   - Propose the exact file layout under `crates/vibe-cli/src/commands/workspace_tui/worktrees/` and exact line budgets for every touched file.

Report clearly separating **Observed** (with exact `file:line`), **Proposed Design**, and **Open Decisions / Verification Needs**.

Placement: this machine (local), the user named it.
