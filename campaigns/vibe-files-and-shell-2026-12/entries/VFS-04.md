# VFS-04 — Encapsulated `FileManagerWidget` (`SinglePane` + `DualPane` MC), `[3] Files`, `vibe files` & Launch Mode CLI

Outcome: Cleanly encapsulated `workspace_tui/file_manager/` (`SinglePane` + `DualPane` MC modes, pure `FileManagerAction` intents, bounded 64 KiB binary-safe `F3` viewer, foreground `F4` `$VISUAL`/`$EDITOR` taking precedence over global `F4` on `Files`, staged no-clobber `vibe-reflink` CoW `F5` copy, same-volume no-replace `F6` move refusing `EXDEV`, exclusive single-component `F7` mkdir, live Git-inventory worktree/ancestor/`.git`-guarded `DangerModal` `F8` delete, `=` parent/primary opposite-pane compare, `o`/`w`/`a` cross-links, mouse `HitMap`) powers `[3] Files` and `vibe files [+zen|+full|+simple|--default-mode <m>] [left] [right]`; `cli.rs` + `cli/files.rs` + `cli/wt.rs` + `cli/inspect.rs` preserve raw `OsString` / `--` delimiter provenance across `vibe files`, `vibe tree`, and `vibe wt`/`worktree` (including bare `vibe wt` and `-C <path>`); `HostHooks.open_full` hands off `+simple` picker escalation into `WorkspaceApp(Worktrees, Full)`; `main.rs` stays strictly `< 600` lines (594 lines!) and every `file_manager/**` file stays strictly `< 450` lines!
Write:   `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/{command.rs,inspect.rs,wt.rs,files.rs,mcp_inventory_tests.rs}`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/commands/{mod.rs,files.rs}`, `crates/vibe-cli/src/commands/tree/mod.rs`, `crates/vibe-cli/src/commands/wt/mod.rs`, `crates/vibe-cli/src/commands/workspace_tui/**`, `crates/vibe-cli/tests/cli_wt_files.rs`
Check:   `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe vfs4_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_files vfs4_ && cargo test -p vibe-cli --test cli_wt_files --test cli_wt_family --test cli_wt_agent --test cli_wt_parity && cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe && cargo xtask fs-guard check && cargo xtask conform check`
State:   accepted c7a36138a, packets 1/6, failed checks 0/2
Note:    Depends on: VFS-03. Spec: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL`. Keep EVERY file in `file_manager/**` strictly `< 450` lines, `main.rs` strictly `< 600` (594!), and ALL other touched/new files strictly `< 600` lines!

## Required Implementation Details (Post-Gate F)
1. **Encapsulated `FileManagerWidget` (`crates/vibe-cli/src/commands/workspace_tui/file_manager/` — EVERY `.rs` file strictly `< 450` lines!):**
   - `mod.rs`: `FileManagerWidget::new(mode, left, right)`, `FileManagerMode::{SinglePane, DualPane}`, `draw`, `handle`, `apply_probe_updates`, `visible_probe_requests`. ZERO dependency on `WorkspaceApp` or `Screen`!
   - `state.rs`: focus, modal/filter/viewer state, pure outbound `FileManagerAction` enum (`OpenProjectInTree`, `JumpToWorktree`, `OpenInDualFiles`, `LaunchAgentHere`, `RunExternalEditor`, `RequestFsOp`, `Notify`).
   - `pane.rs`: off-thread directory listing (bounded/paged), stable OS-path identity selection across refreshes, live `/` filter, `.` hidden toggle, `Space`/`Ins` multi-select, `Ctrl+U` swap, `Alt+I` sync, `~` home, `=` open verified family parent (else primary) worktree in opposite pane.
   - `render.rs`: 1 or 2 themed panes using `PROP-037` `Role::VibeOrange` (`◧`) and `Theme::worktree_accent` (`▎`, `[branch]`) from shared `DirMetaCache` (zero blocking FS calls in `render`!), per-pane `HitMap`, status bar (`CoW ✓` / `CoW OK` on ASCII).
   - `input.rs`: EN/RU physical-key command matching (`o`/`щ`, `w`/`ц`, `a`/`ф`), modal/filter precedence before commands, `F3`–`F8` handled locally on `Files` BEFORE global `F4` screen-cycling!
   - `viewer.rs`: off-thread bounded `64 KiB + 1` regular-file preview, NUL/binary detection, ANSI/control sanitization, scroll, `Esc` returns to exact row.
   - `ops.rs` (split pure safety checks into `ops_guard.rs` if approaching 400 lines!):
     - `F5` copy: reject self/descendant/overlapping multi-selection, default no-clobber (existing dir = conflict, no implicit merge), stage into private sibling on destination volume via `vibe-reflink` `LinkMode::Auto` (symlinks preserved verbatim, special files rejected), publish via pinned no-replace (`vibe_safefs` / `hard_link`+unlink or `rename_noreplace` seam, cleaning up staging on destination conflict!), report `CoW ✓` (`CoW OK` ASCII) ONLY on confirmed reflink/clone counts!
     - `F6` move/rename: same-volume no-replace rename (refusing occupied target and `EXDEV` preserving source!), enforcing the exact same live worktree/admin guard as `F8`!
     - `F7` mkdir: validate one single native component (no `/`, `..`, absolute/drive), pinned-parent exclusive create!
     - `F8` delete: `DangerModal` (`deny`/`Esc` default) + execution-time revalidation against **fresh read-only Git inventory + descendant `.git`/admin scan** (NEVER trusting `DirMetaCache` alone!); refuses registered worktrees (primary, linked, unmanaged, locked/prunable), their ancestors, nested independent repos, and `.git`/common admin dirs (directing to `vwt remove`); unlinks leaf symlinks/junctions without recursing into targets!
2. **Pre-Dispatch CLI Grammar (`cli.rs`, `cli/files.rs`, `cli/wt.rs`, `cli/inspect.rs`, `cli/command.rs`) & `HostHooks.open_full`:**
   - Declare `pub mod files;` in `crates/vibe-cli/src/cli.rs`, add `Command::Files(FilesArgs)` in `cli/command.rs`, add **EXACT 1-line arm in `main.rs`** (`594` lines < 600!), mark interactive in `command_progress.rs`, add `rule("files", InteractiveTuiOrShell)` in `mcp_inventory_tests.rs`.
   - Retain raw `OsString` / `--` delimiter provenance before Clap dispatch in `cli.rs` (or typed `FilesArgs` / `WtArgs` with optional subcommand + mutually exclusive mode tokens!) so:
     - `vibe files [+zen|+full|+simple|--default-mode <m>] [left] [right]` works even outside a Vibe/Git repo, honors `--` (`vibe files -- +zen` opens path `+zen`), and rejects an explicit second pane with `+simple`;
     - `vibe tree [+zen|+full|+simple|--default-mode <m>]` preserves `--json`, `--plain`, `--layers`;
     - `vibe wt` / `vibe worktree` accepts bare launch, `-C <path> +full|+zen|+simple`, and `--default-mode <m>`, rejecting `--default-mode` combined with `+mode` or mutation verbs!
   - Wire `HostHooks.open_full` in `commands/wt/mod.rs` to launch `WorkspaceApp` at `(Screen::Worktrees, ShellMode::Full, selected_path)`!
   - Wire `WorkspaceApp` `Screen::Files` to real `FileManagerWidget(DualPane)`, `ForegroundRequest::Editor` (`$VISUAL`/`$EDITOR` without shell interpolation, clean terminal release/re-entry & probe generation invalidation!) and `ForegroundRequest::Agent` (reusing unified `commands/wt/agent.rs`!).
3. **Bounded Witness Tests (`--bin vibe vfs4_` + `crates/vibe-cli/tests/cli_wt_files.rs`, `< 520` lines):**
   - Unit/headless (`--bin vibe vfs4_`):
     - `vfs4_f8_refuses_registered_primary_linked_unmanaged_ancestor_nested_and_git_dir_even_empty_cache`
     - `vfs4_f8_unlinks_symlink_without_deleting_target_and_defaults_deny_on_esc`
     - `vfs4_f5_stages_no_clobber_refuses_self_overlap_existing_dir_and_reports_truthful_cow`
     - `vfs4_f6_same_volume_rename_refuses_occupied_exdev_and_worktree_and_f7_rejects_traversal`
     - `vfs4_f3_viewer_bounds_binary_strips_ansi_scrolls_and_returns_to_exact_row`
     - `vfs4_headless_single_and_dual_pane_marks_filter_swap_sync_parent_compare_mouse_and_f4_precedence`
     - `vfs4_worktrees_bridge_files_links_and_foreground_editor_agent_handoff_invalidate_probes`
   - Real-binary CLI (`crates/vibe-cli/tests/cli_wt_files.rs`, `--test cli_wt_files vfs4_`):
     - `vfs4_default_mode_cli_persists_without_project_or_tty_and_one_shot_does_not_overwrite`
     - `vfs4_files_non_tty_refuses_cleanly_handles_double_dash_plus_zen_and_rejects_simple_second_pane`
     - `vfs4_wt_worktree_and_tree_mode_precedence_chdir_and_conflict_rejection`
