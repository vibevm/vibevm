##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this brief and the modules you inspect. Make ZERO edits to product/source files — this is a strictly read-only Mode 1 audit!

# Mode 1 Scout 2 (Cycle B) — `DirMetaCache`, Two-Phase `AsyncDirProber` & Encapsulated `FileManagerWidget` (`vibe files`)

- **Campaign:** `vibe-files-and-shell-2026-12`
- **Write ONLY this report:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/raw/scout-2-dir-cache-and-file-manager.md`
- **Read first:**
  - `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/VISION.md`
  - `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/SCOPE.md`
  - `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/BASELINE.md`

## Audit Questions (Line-Cited Evidence Required)
1. **Persistent `DirMetaCache` & Two-Phase Non-Blocking `AsyncDirProber`:**
   - Inspect `crates/vibe-cli/src/commands/workspace_tui/tui_store.rs` (+ `tui_store/{filesystem.rs,tree.rs}`), `workspace_tui/mod.rs` (event loop & `rat_salsa` timers/channels), and `crates/vibe-wt/src/family/{model.rs,store.rs,inventory.rs}`.
   - Design `DirMetaCache` (schema v1, LRU cap, `dir_mtime_ms` fast invalidation, persisted atomically via `tui_store` under `dir_meta_cache.json`) storing: `path`, `vibe_coord`, `vibe_kind`, `git_common_dir`, `family_id`, `parent_family_id`, `worktree_branch`, `is_primary_worktree`, `rainbow_slot`, `wt_slot`, `dirty_summary`, `ahead_behind`, `lock_holder_count`, `probed_at_unix_ms`, `dir_mtime_ms`.
   - Design the exact **Phase A (`< 1 ms`, pure FS, ZERO git subprocesses!)** probe logic:
     - Bounded no-follow read of `<dir>/vibe.toml` extracting `[project]` / `[package]` `group`/`name` cleanly (without running full manifest validation!).
     - No-follow inspection of `<dir>/.git` (directory vs `gitdir: <path>` file → read `HEAD` + `commondir` → read `<git_common_dir>/vwt/family.json` read-only via `vibe_wt::family::FamilyStore::read` — NEVER acquiring write locks during UI browsing!) to assign exact `rainbow_slot`, `family_id`, `branch`, `is_primary`!
   - Design **Phase B** (bounded worker pool + generation-token cancellation on scroll/chdir, delivering `AppEvent` / channel updates polled by `rat_salsa` without blocking UI frames!).
2. **Cleanly Encapsulated `FileManagerWidget` (`SinglePane` + `DualPane` MC):**
   - Inspect `crates/vibe-cli/src/commands/tree/tui/ui/{data_table.rs,danger_modal.rs,hit_map.rs,card.rs}` and `workspace_tui/{jobs.rs,task_runner.rs,runtime_project.rs}` plus `crates/vibe-reflink/src/lib.rs` and `crates/vibe-safefs/src/lib.rs`.
   - Design the exact decoupled module structure under `crates/vibe-cli/src/commands/workspace_tui/file_manager/` (`mod.rs`, `state.rs`, `pane.rs`, `render.rs`, `input.rs`, `viewer.rs`, `ops.rs`, `prober.rs` — every file strictly `< 450` lines!):
     - `FileManagerMode::{SinglePane, DualPane}`
     - Pure outbound `FileManagerAction` enum (`OpenProjectInTree`, `JumpToWorktree`, `OpenInDualFiles`, `LaunchAgentHere`, `RunExternalEditor`, `RequestFsOp`, `Notify`)
     - MC features: `Tab` switch pane, `Enter` enter dir / preview, `Backspace` parent, `Space`/`Ins` multi-select, `Ctrl+U` swap panes, `Alt+I` sync opposite pane, `/` live filter, `.` toggle hidden, `~` home, `=` open parent/main worktree in opposite pane, `F3` built-in viewer, `F4` external `$VISUAL`/`$EDITOR` (how does `workspace_tui` suspend/resume raw mode cleanly for external commands?), `F5` `vibe-reflink` CoW copy (showing CoW ✓ status!), `F6` move/rename, `F7` mkdir, `F8` delete via `DangerModal` with **registered Git worktree refusal guard**!
     - Cross-link hotkeys (`o` → open Vibe project in `Tree`, `w` → jump to `Worktrees` for this repo/worktree, `a` → launch agent via unified `vibe wt agent`).
3. **Minimal Bridge `[2] Worktrees` Tab & `vibe files` CLI Entrypoint:**
   - Inspect `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/main.rs` (593 lines — NOTE only 6 lines headroom! Show how to add `Command::Files` cleanly without crossing 600 lines in `main.rs`!).
   - Specify the lean `[2] Worktrees` bridge tab in Cycle B (so tab `[2]` is real, usable, and tests `Files ↔ Worktrees ↔ Tree` cross-navigation immediately, while keeping Cycle C's dual-pane List/Bricks/Squarified Treemap cleanly modular!).

## Output Format
Write a concise, line-cited Markdown report to `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/raw/scout-2-dir-cache-and-file-manager.md` separating **Observed (line-cited)** from **Proposed Design** and **Open Risks**. Call `worker_done` with `reportPath`.

Placement: this machine (local), the user named it.
