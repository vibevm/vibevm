##subagent-quiet-clause

# Mode 1 Cold Skeptic — Adversarial Risk Audit for Cycle C (`vibe-tree-worktrees-2026-12`)

You are a **read-only** Process Neon Mode 1 cold skeptic for Cycle C (`vibe-tree-worktrees-2026-12`) pinned at `ba17eab3f60741dcac4631da0853fc7143792301`. Do NOT edit any product files, do NOT run `cargo build`/`cargo test`, and do NOT commit anything. Write your complete, severity-ranked adversarial audit report ONLY to:
`/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/audit/raw/cold-skeptic.md`

## Files to Read (Pin Every Finding to Exact File:Line)
1. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/VISION.md`
2. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/audit/SCOPE.md`
3. `crates/vibe-cli/src/commands/workspace_tui/{mod.rs,shell.rs,chrome.rs,navigation.rs,mouse.rs,jobs.rs,foreground.rs,settings_screen.rs,runtime_project.rs}`
4. `crates/vibe-cli/src/commands/workspace_tui/worktrees/mod.rs`
5. `crates/vibe-cli/src/commands/workspace_tui/dir_prober/{mod.rs,phase_a.rs,phase_b.rs}`
6. `crates/vibe-cli/src/commands/workspace_tui/file_manager/{mod.rs,input.rs,ops.rs,ops_guard.rs,pane.rs,render.rs}`
7. `crates/vibe-cli/src/commands/workspace_tui/{search_everywhere.rs,search_providers.rs,search_render.rs}`
8. `crates/vibe-cli/src/commands/tree/tui/{theme/worktree_color.rs,settings/ui_prefs.rs,snapshot.rs}`
9. `crates/vibe-cli/src/commands/wt/{mod.rs,agent.rs}` and `crates/vibe-cli/src/commands/agent/launch/worktree_mods.rs`
10. `crates/vibe-wt/src/{ops_remove.rs,ops_merge.rs,ops_switch.rs,family/store.rs,family/reconcile.rs}` (inspect failure modes & safety invariants)

## Adversarial Threat & Failure-Mode Checklist
Hunt aggressively for concrete hazards and rank them `CRITICAL` / `HIGH` / `MEDIUM`:
1. **Squarified Treemap & 2D Geometry Hazards:**
   - Tiny terminal areas (`40×12`, `60×15`), zero-width/zero-height slices when `N = 50..100` worktrees, integer rounding overflow or overlapping rects, 2D arrow navigation getting trapped or skipping tiny tiles, disconnected/stale/cyclic `family.json` graphs, detached HEADs, missing parents, Unicode/CJK/ANSI-injection branch names, Tier 0 strict ASCII rendering.
2. **Worktree Mutation Safety Inside `[2] Worktrees` (`n`, `m`, `d`):**
   - What happens if a user removes (`d`) the worktree currently open in the right-pane `FileManagerWidget`, OR the worktree currently loaded as `WorkspaceApp.root` in `[1] Tree`, OR a non-leaf family parent?
   - Could background `jobs.rs` / `AsyncDirProber` race with `ops_remove` / `ops_merge` / `ops_switch` or hold an open directory handle (especially on Windows!)?
   - Could any TUI shortcut accidentally bypass `vibe-wt`'s 6 unconditional safety gates or Worktree Family's non-leaf guard or dirty-transfer contract?
3. **`+wtui` Selection Mode & Terminal Lifecycle Hazards:**
   - Running `WorkspaceApp` for `vibe agent <agent> +wtui`: terminal raw-mode / alternate-screen / Kitty-keyboard restoration BEFORE spawning the foreground agent; what if the user triggers `a` (agent launch) or `F4` (editor) or switches tabs inside selection mode?!
   - Non-TTY handling (`cli_wt_agent_lifecycle`), `--dry-run --json` purity (MUST NEVER open TUI or write settings!), `+wtui +simple` / `default_mode = simple` compatibility.
4. **Embedded `FileManagerWidget` & `AsyncDirProber` Collisions:**
   - `AsyncDirProber` pane IDs, generation cancellation, and focus routing (`Tab`, `F3`, `F4`, `F5`, `F6`, `F7`, `F8`, `q`, `Esc`, `Ctrl+Shift+Z`, `F1`) when `FileManagerWidget(SinglePane)` is embedded inside `[2] Worktrees` vs standalone in `[3] Files`.
   - Does pressing `F8` in the right pane of `[2] Worktrees` still enforce the full live Git-inventory worktree guard? Does `F4` still suspend/resume cleanly and restore `[2] Worktrees` selection and zoom stack?
5. **Settings & Color Consistency Drift:**
   - Live toggles (`v`, `h`, `c`, `z`) on `[2] Worktrees` vs `[7] Prefs -> Worktrees`: stale cached state, read-only `VIBE_SETTINGS` failure handling, and zoom-level re-coloring accidentally mutating global `DirMetaCache` rainbow slots! (CRITICAL check: zoom-level re-coloring MUST be view-local only, NEVER corrupting `DirMetaCache` slots used by `Files`/`chrome`!)
6. **Line-Budget, `fs-guard`, `conform`, and Golden-Test Hazards:**
   - Identify every file approaching 600 lines, any raw `std::fs` / `std::env` / `.unwrap()` traps for `fs-guard` / `conform`, and any risk to the 5 bare-Tree snapshot goldens.

For each finding, include: severity, exact baseline `file:line` citation, concrete failure scenario, required contract invariant, and required Mode 3 acceptance witness.

Placement: this machine (local), the user named it.
