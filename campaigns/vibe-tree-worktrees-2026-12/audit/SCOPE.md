# Mode 1 Scope — Cycle C (`vibe-tree-worktrees-2026-12`)

## In Scope
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/**` (full two-pane `[2] Worktrees` UI, List/Bricks/Treemap layouts, toolbar, modals/actions, embedded `FileManagerWidget(SinglePane)`, live sync with `WorktreePrefs` & `WorktreeColorPolicy`)
- `crates/vibe-cli/src/commands/workspace_tui/{mod.rs,shell.rs,chrome.rs,navigation.rs,screens.rs,mouse.rs,jobs.rs,foreground.rs,help_modal.rs,settings_screen.rs,files_bridge.rs}`
- `crates/vibe-cli/src/commands/workspace_tui/{search_everywhere.rs,search_providers.rs,search_render.rs,omni.rs,quick_actions.rs,runtime_project.rs}`
- `crates/vibe-cli/src/commands/workspace_tui/{repos/**,contrib/**,contrib_bridge.rs}` (narrow worktree badge & jump seams only)
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/**` & `tui_store/dir_meta_cache.rs` (only if extra fields like `disk_saved_bytes` / `lock_holder_count` / `family_document` snapshot are needed for Treemap/List)
- `crates/vibe-cli/src/commands/wt/{mod.rs,agent.rs}` & `crates/vibe-cli/src/commands/agent/launch/worktree_mods.rs` (`+wtui` Zen selection mode + `+simple` fallback)
- `crates/vibe-cli/src/commands/tree/tui/settings/ui_prefs.rs` & `crates/vibe-cli/src/commands/prefs/tui/settings.rs` (only if extra `WorktreePrefs` fields like `right_pane_visible` / `split_percent` / `treemap_metric` are needed)

## Out of Scope
- `crates/vibe-wt/src/family/**` storage format changes (Cycle A is frozen)
- `crates/vibe-cli/src/main.rs` (already 594 lines; zero changes needed)
- Bare-Tree 5 snapshot goldens (`crates/vibe-cli/src/commands/tree/tui/goldens/**` MUST remain unchanged)
- Pre-existing untouched baseline lints (`commands/init/mod.rs:569`, `vibe-wt/src/ops_inspect/df.rs:3:11`, `vibe-app/tests/corporate_*.rs`)
