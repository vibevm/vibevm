# Phase 0 Vision — Cycle B: `vibe-files-and-shell-2026-12`

- **Parent Master Vision:** [vibe-tree-worktrees-files-vision.md](/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/vibe-tree-worktrees-files-vision.md)
- **Campaign:** `vibe-files-and-shell-2026-12` (Cycle B of 3: Cycle A `worktree-family` done at `41599e273` → **Cycle B `vibe-files-and-shell`** → Cycle C `vibe-tree-worktrees`)
- **Base Commit:** `41599e273` (`main`, unpushed local tip after Cycle A `worktree-family-2026-12`)

## Goal
Build the shared TUI shell foundation, palette/color system, async directory/worktree metadata cache, and cleanly encapsulated Midnight Commander-grade File Manager (`vibe files` / `[3] Files`) inside `vibe tree`:
1. **Three UI modes (`+full`, `+zen`, `+simple`) & unified persistent default setting:**
   - `ShellMode::{Full, Zen}` in `WorkspaceApp` (`+zen` hides the top 1-row chrome bar completely and auto-escalates `Zen → Full` whenever any action targets another tab/section).
   - Manual toggle via `Ctrl+Shift+Z` / `Ctrl+Shift+Я` (with Kitty/CSI-u enhancement flags cleanly pushed/popped, plus fallbacks `Alt+Z`/`Alt+Я`, `F11`, chrome pill, and `F1` action) + EN/RU physical-key normalization.
   - `+simple` preserves the lightweight `vibe-wt` picker AND adds an explicit `[F] Full mode` (`Ctrl+Shift+Z` / `Ctrl+Shift+Я`) handoff into `vibe tree +full` on `[2] Worktrees`.
   - Persistent `default_mode = full | zen | simple` configurable BOTH from CLI (`--default-mode` / one-shot `+full`/`+zen`/`+simple` on `vibe tree`, `vibe wt`, `vibe worktree`, `vibe files`, `vwt`) AND graphically in unified `[7] Prefs`!
   - Ratified 7-tab order: `[1] Tree`, `[2] Worktrees`, `[3] Files`, `[4] Repos`, `[5] Network`, `[6] Contribute`, `[7] Prefs` (with `[2] Worktrees` active as a clean bridge ready for Cycle C's dual-pane List/Bricks/Treemap!).
2. **`PROP-037` Color & Glyph Extensions:**
   - `Role::VibeOrange` across all 5 palettes (`catppuccin`, `misanthropic`, `rose_pine`, light/dark) + Vibe folder / worktree stripe glyphs (`◧`, `▎`, `⎇`, `★` rich / ASCII fallback).
   - Adaptive 8-hue rainbow palette + perceptual OKLCH/HSL family shade ramps + Monochrome override (toggleable + single color choice persisted in `[7] Prefs → Worktrees`).
3. **Shared `DirMetaCache` + Two-Phase Non-Blocking `AsyncDirProber`:**
   - Persisted under `tui_store/dir_meta_cache.json` (schema-versioned, LRU-bounded, `dir_mtime_ms` invalidation).
   - Phase A (`< 1 ms`, pure FS, zero git subprocesses): probes visible dirs for `vibe.toml` (orange Vibe folder + coord) and `.git`/`gitdir:` + `HEAD` + `<git_common_dir>/vwt/family.json` (instant `git_common_dir`, `family_id`, `parent_family_id`, `branch`, `rainbow_slot`).
   - Phase B (bounded background worker pool with generation cancellation): lazy dirty status / ahead-behind / locks without ever blocking UI frames.
4. **Encapsulated `FileManagerWidget` (`SinglePane` + `DualPane`) & `[3] Files` / `vibe files`:**
   - Standalone reusable widget under `workspace_tui/file_manager/` emitting clean `FileManagerAction` intents (zero coupling to other tabs, ready for Cycle C embedding in `[2] Worktrees` right pane!).
   - Full Midnight Commander ergonomics (`Tab`, `Enter`, `Backspace`, `Space`/`Ins` multi-select, `Ctrl+U` swap, `Alt+I` sync, `/` filter, `.` hidden, `~` home, `=` open parent/main worktree in opposite pane, `F3` viewer, `F4` `$EDITOR`, `F5` `vibe-reflink` CoW copy, `F6` move/rename, `F7` mkdir, `F8` safe delete via `DangerModal` with registered-worktree guard, mouse `HitMap`, and hotkeys `o` → `Tree`, `w` → `Worktrees`, `a` → unified `vibe wt agent`!).
