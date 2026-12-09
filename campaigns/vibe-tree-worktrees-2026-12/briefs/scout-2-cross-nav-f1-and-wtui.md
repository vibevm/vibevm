##subagent-quiet-clause

# Mode 1 Scout 2 — Cross-Tab Navigation (`F1` Search Everywhere, `Tree`/Chrome Badge, `Repos`/`Contribute`) & `+wtui` Zen Selection

You are a **read-only** Process Neon Mode 1 scout for Cycle C (`vibe-tree-worktrees-2026-12`) pinned at `ba17eab3f60741dcac4631da0853fc7143792301`. Do NOT edit any product files, do NOT run `cargo build`/`cargo test`, and do NOT commit anything. Write your complete, line-cited audit report ONLY to:
`/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/audit/raw/scout-2-cross-nav-f1-and-wtui.md`

## Files to Read (Pin Every Claim to Exact File:Line)
1. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/VISION.md`
2. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/audit/SCOPE.md`
3. `crates/vibe-cli/src/commands/workspace_tui/{chrome.rs,mod.rs,shell.rs,navigation.rs,screens.rs,mouse.rs,runtime_project.rs,help_modal.rs}`
4. `crates/vibe-cli/src/commands/workspace_tui/{search_everywhere.rs,search_providers.rs,search_render.rs,omni.rs,quick_actions.rs}`
5. `crates/vibe-cli/src/commands/workspace_tui/contrib_bridge.rs` and `crates/vibe-cli/src/commands/workspace_tui/contrib/` (find where local repo/worktree paths and return breadcrumbs `← [4] Contribute` / `← [6] Contribute` live!)
6. `crates/vibe-cli/src/commands/workspace_tui/repos/{mod.rs,package_card.rs,package_card_render.rs,repo_card.rs,repo_card_render.rs,project_jump.rs,render.rs}` (find where local package/checkout paths and cross-tab jumps live!)
7. `crates/vibe-cli/src/commands/wt/{mod.rs,agent.rs}`
8. `crates/vibe-cli/src/commands/agent/launch/{worktree_mods.rs,worktree_exit.rs,request.rs,preview.rs}`
9. `crates/vibe-cli/src/commands/tree/mod.rs` and `crates/vibe-cli/tests/{cli_wt_agent.rs,cli_wt_agent_lifecycle.rs,cli_wt_family.rs,cli_wt_files.rs}`

## Audit Questions to Answer with Exact Code Citations
1. **`F1` / Double-Shift Search Everywhere (`WT` + `DIR` Providers & Quick Actions):**
   - Inspect exact item kinds, scoring, rendering (`search_render.rs`), key handling (`Enter` vs `Alt+Enter`!), and provider inputs (`search_providers.rs`, `search_everywhere.rs`, `quick_actions.rs`, `omni.rs`).
   - How should `WT` (worktree branches, paths, family IDs, rendered with the worktree's rainbow/family accent color!) and `DIR` (`DirMetaCache` Vibe projects & cached directories) be sourced without blocking `F1` open latency?
   - Exact behavior of `Enter` on `WT` (`navigate(Screen::Worktrees, NavIntent::FocusWorktree { common_dir, path })`), `Alt+Enter` on `WT` (`navigate(Screen::Tree, NavIntent::OpenProject(path))`), `Enter` on `DIR` (`navigate(Screen::Files, NavIntent::OpenFiles { left: path, right: None })` or `OpenProject` on Vibe projects?), plus `F1` actions (`Toggle Zen/Full`, `Worktrees: List/Bricks/Treemap`, `Worktrees: Toggle Family`, `Worktrees: Toggle Color`, `Worktrees: New Child`).
   - Verify how `navigate(...)` auto-escalates `Zen -> Full` when `F1` jumps to another tab!
2. **`[1] Tree` & `chrome.rs` Rainbow Active-Worktree Badge + Return Breadcrumb (`← [2] Worktrees`):**
   - Inspect `chrome.rs`, `mouse.rs`, and `contrib_bridge.rs` / `runtime_project.rs` to see how `chrome.rs` currently renders tabs, breadcrumbs (`← [6] Contribute` or similar), hit-targets (`HitTarget`), and active project info.
   - Where should the clickable rainbow active-worktree badge (`▎⎇ branch #slot`, styled with the exact `Theme::worktree_accent` used by `Worktrees` & `Files`) sit, what happens on narrow widths / Tier 0 ASCII, and how should `Alt+W` / mouse click jump to `[2] Worktrees` focusing the current worktree?
   - How should the return breadcrumb `← [2] Worktrees` work when jumping `Worktrees -> Tree` via `OpenProject` (matching existing `Contribute -> Tree` breadcrumb semantics without breaking bare-Tree goldens)?
3. **`[4] Repos` and `[6] Contribute` Worktree Integration:**
   - Identify the exact structs and render/input seams in `repos/` and `contrib/` that know a local filesystem path (local repo root, package path, maintainer checkout).
   - How can they query `DirMetaCache` (or a lightweight read-only lookup) to display a colored worktree marker and trigger `navigate(Screen::Files, ...)` / `navigate(Screen::Worktrees, NavIntent::FocusWorktree { .. })` cleanly without bloating those files past `< 600` lines?
4. **`+wtui` Transition (`WorkspaceApp(Worktrees, Zen)` Selection Mode vs `+simple` Fallback):**
   - Trace every current call site of `vibe_wt::picker::run_picker` in `crates/vibe-cli/src/commands/wt/{mod.rs,agent.rs}` and `crates/vibe-cli/src/commands/agent/launch/**`.
   - Design the clean `WorkspaceApp` selection-mode entry point (e.g., `run_worktree_selector(root, mode, offline) -> Result<Option<PathBuf>>`) so:
     - `vibe agent <agent> +wtui` checks unified `default_mode`: if `Simple` (or explicit `+simple`), runs `vibe_wt::picker::run_picker`; otherwise runs `WorkspaceApp` in `Worktrees` + `ShellMode::Zen` (or `+full` if explicitly requested) in selection mode!
     - Confirming a worktree returns `Ok(Some(selected_path))` AFTER restoring the terminal cleanly, and `wt/agent.rs` proceeds with its exact existing `WorktreeLease` + PROP-076 launch!
     - Cancelling (`q`/`Esc`) returns `Ok(None)` cleanly without launching an agent.
     - What if the user presses `Ctrl+Shift+Z` inside `+wtui` selection mode? They can inspect `Tree`/`Files` in `+full`, then return to `[2] Worktrees` and press `Enter` to confirm the selection — OR clarify exact UX so `Enter` in selection mode vs normal mode is unambiguous!
     - Check every existing integration test in `cli_wt_agent*.rs`, `cli_wt_family.rs`, `cli_wt_files.rs` for any non-TTY or flag-parsing impact!
5. **Line-Budget Inventory:**
   - List exact current line counts and headroom for every file Scout 2 recommends touching, flagging any file near 450–600 lines that needs helper extraction.

Report clearly separating **Observed** (with exact `file:line`), **Proposed Design**, and **Open Decisions / Verification Needs**.

Placement: this machine (local), the user named it.
