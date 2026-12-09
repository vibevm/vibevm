# Intent — `chg-cc18aa0206f4d174c3e5ecd1c12a4a43` (`vibe-files-and-shell`)

Implement Cycle B of the Vibe Tree Worktrees & Files Master Vision:
- Descriptor-driven 7-tab `WorkspaceApp` (`[1] Tree`, `[2] Worktrees`, `[3] Files`, `[4] Repos`, `[5] Network`, `[6] Contribute`, `[7] Prefs`) with `ShellMode::Full` and chrome-less `ShellMode::Zen` (auto-escalating to `Full` on committed cross-tab navigation through one guarded `navigate` seam, manually toggled via `Ctrl+Shift+Z` / `Ctrl+Shift+Я` + `Alt+Z`/`Alt+Я`/`F11`/`F1` action/chrome pill) + `+simple` picker escalation (`[F] Full mode`).
- Unified user preferences (`vibe.ui.default_mode`, `vibe.worktrees.{color_heuristic, monochrome_role, default_view, family_mode}`) editable graphically in `[7] Prefs` and via CLI `--default-mode` + one-shot `+full`/`+zen`/`+simple` flags on `vibe tree`, `vibe files`, `vibe wt`/`vibe worktree`, and `vwt`.
- `PROP-037` `Role::VibeOrange`, 8-hue rainbow palette + OKLCH gamut-clamped family shade ramps + monochrome override across all 7 palettes and 4 tiers, plus rich/ASCII folder & worktree glyphs.
- Bounded lock-free `FamilyStore::read()` + shared advisory `DirMetaCache` + two-phase non-blocking `AsyncDirProber`.
- Encapsulated reusable `FileManagerWidget` (`SinglePane` + `DualPane` MC modes, pure `FileManagerAction` intents, bounded `F3` viewer, foreground `F4` editor & `a` agent handoff between `run_tui` sessions, staged no-clobber CoW `F5` copy, same-volume no-replace `F6` move, exclusive single-component `F7` mkdir, live Git-inventory worktree-guarded `DangerModal` `F8` delete), `[3] Files`, `[2] Worktrees` bridge, and `vibe files` CLI.

Authoritative contract: `campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`.
Spec anchor: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL`.
