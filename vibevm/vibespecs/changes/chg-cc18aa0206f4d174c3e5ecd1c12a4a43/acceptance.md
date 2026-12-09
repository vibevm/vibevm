# Acceptance — `chg-cc18aa0206f4d174c3e5ecd1c12a4a43` (`vibe-files-and-shell`)

1. All 7 `PROP-037` palettes × 4 tiers pass `Role::VibeOrange`, 8-hue rainbow, OKLCH shade ramp, monochrome override, and Tier 0 ASCII checks; all 5 existing bare-Tree golden snapshots remain byte-identical.
2. Unified settings (`vibe.ui.default_mode`, `vibe.worktrees.*`) round-trip through `[7] Prefs` and CLI `--default-mode`, while one-shot `+full`/`+zen`/`+simple` do not mutate persisted defaults.
3. `WorkspaceApp` passes headless 7-tab, Zen chrome-hiding, auto-escalation on committed cross-tab navigation (leaving Zen intact on failed/dirty/same-tab actions), EN/RU command-key matching (`Ctrl+Shift+Я`, `w/ц`, `o/щ`, `a/ф`), and `Files`-local `F4` precedence tests.
4. `vibe-wt` `+simple` picker returns `PickerOutcome::OpenFull(PathBuf)` on `[F]`/`Ctrl+Shift+Z`, invokes `HostHooks.open_full` AFTER restoring stderr terminal state, and standalone `vwt` delegates cleanly without a `vibe-cli` dependency (`--no-default-features` green).
5. `FamilyStore::read()` enforces 1 MiB no-follow cap; `DirMetaCache` enforces 1,024-entry / 2 MiB LRU caps; `AsyncDirProber` Phase A runs zero Git subprocesses, handles oversized `vibe.toml`/`.git`/symlinks safely, and Phase B respects generation cancellation.
6. `FileManagerWidget` passes `SinglePane` and `DualPane` tests: bounded 64 KiB binary-safe `F3` viewer, staged no-clobber CoW `F5` copy (refusing self/descendant), same-volume `F6` move (refusing `EXDEV` and worktrees), single-component `F7` mkdir, and `F8` delete refusing registered worktrees/ancestors/`.git` even with an empty cache.
7. `vibe files`, `vibe tree`, `vibe wt`/`worktree`, `mcp_inventory`, `vibe check`, `fs-guard`, `conform`, `specmap`, and Windows GNU cross-check all pass.
