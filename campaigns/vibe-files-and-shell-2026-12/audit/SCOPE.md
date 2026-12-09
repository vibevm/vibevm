# Mode 1 Scope — Cycle B: `vibe-files-and-shell-2026-12`

## In Scope (Cycle B)
- `crates/vibe-wt`:
  - Upgrade `+simple` picker (`crates/vibe-wt/src/picker/**`) with explicit `[F] Full mode` / `Ctrl+Shift+Z` (`Ctrl+Shift+Я`) action returning a clean `PickerOutcome::OpenFull(PathBuf)` (keeping `--no-default-features` green and zero `vibe-cli` dependency!), plus forwarding `vwt +full` / `+zen` / `+simple` / `--default-mode` cleanly when delegating to sibling `vibe`.
- `crates/vibe-cli`:
  - `PROP-037` theme tokens (`Role::VibeOrange`, 8-hue rainbow palette + OKLCH/HSL family shade ramp + monochrome override, `Glyphs` folder/worktree tokens) across all 5 palettes + Tier 0 ASCII.
  - `WorkspaceApp` shell upgrades: 7-tab order (`[1] Tree [2] Worktrees [3] Files [4] Repos [5] Network [6] Contribute [7] Prefs`), `ShellMode::{Full, Zen}` with chrome hiding & auto-escalation `Zen → Full`, `Ctrl+Shift+Z`/`Ctrl+Shift+Я` + `Alt+Z`/`Alt+Я`/`F11` + Kitty keyboard enhancement lifecycle, EN/RU physical-key normalization, unified persistent `default_mode` (`full|zen|simple`) and Worktrees/Color prefs in `[7] Prefs` + CLI flags (`+full`, `+zen`, `+simple`, `--default-mode`).
  - `DirMetaCache` (`tui_store/dir_meta_cache.rs`) + two-phase non-blocking `AsyncDirProber` (Phase A pure FS `vibe.toml` + `.git`/`gitdir:` + `family.json`, Phase B lazy git status with generation cancellation).
  - Cleanly encapsulated `FileManagerWidget` (`workspace_tui/file_manager/**`) supporting `SinglePane` and `DualPane` MC modes, `F3` viewer, `F4` external editor, `F5` `vibe-reflink` CoW copy, `F6` move/rename, `F7` mkdir, `F8` `DangerModal` delete with registered-worktree guard, `o`/`w`/`a`/`=` cross-links, and direct `vibe files [+zen|+full] [left] [right]` CLI command.
  - Clean functional `[2] Worktrees` bridge tab (list + `Enter→Tree` + `a→Agent` + `F→Files`) ready for Cycle C's full two-pane List/Bricks/Squarified Treemap upgrade.
- Specs & docs:
  - `PROP-037` / `PROP-074` spec anchor, `specmap.json`, golden snapshots updated intentionally where tab chrome changes, campaign & VibeSDD receipts.

## Explicitly Out of Scope (Deferred to Cycle C `vibe-tree-worktrees`)
- Two-pane `[2] Worktrees` with embedded `FileManagerWidget(SinglePane)` on the right, Brick Grid (`Flat`), and Squarified Treemap Mosaic (`Family` with drill-down + zoom re-coloring).
- Full `F1` Search Everywhere `WT` & `DIR` providers, rainbow active-worktree pill in `[1] Tree` chrome, and deep `Repos`/`Contribute` worktree links.
- Pushing to `origin/main` or updating `~/git/system-vibevm` (explicit owner approval required).
