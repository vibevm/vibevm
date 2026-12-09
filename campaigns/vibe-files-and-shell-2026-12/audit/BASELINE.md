# Mode 1 Baseline — Cycle B: `vibe-files-and-shell-2026-12`

- **Repository:** `/data/git/vibevm`
- **Base Commit:** `41599e273` (local `main`, Cycle A `worktree-family-2026-12` complete)
- **Key Baseline Crates & Modules:**
  - `crates/vibe-cli/src/commands/workspace_tui/` (`mod.rs` 505 lines, `shell.rs` 396 lines, `chrome.rs` 138 lines, `tui_store/**`, `runtime_project.rs`, `settings_screen.rs`)
  - `crates/vibe-cli/src/commands/tree/tui/theme/` (`palette.rs`, `glyphs.rs`, `tier.rs`, `palettes/{catppuccin,misanthropic,rose_pine}.rs`)
  - `crates/vibe-cli/src/commands/prefs/tui/` (unified Settings screen)
  - `crates/vibe-wt/src/picker/` (`model.rs`, `render.rs`, `mod.rs`)
- **Structural & Conform Rules:**
  - Every modified/new production `src/**` file and new integration test file strictly `< 600` lines.
  - `PROP-037`: NO hardcoded RGB literals inside widgets (all colors via `Palette` semantic roles / theme helpers); Tier 0 ASCII must have zero Unicode glyphs.
  - `fs-guard` 0 violations / 0 stale; `conform` 0 new; `vibe-wt` default & `--no-default-features` green; Windows GNU cross-check green.
  - Pre-existing untouched noise: `crates/vibe-cli/src/commands/init/mod.rs:569` (Clippy), `crates/vibe-wt/src/ops_inspect/df.rs:3:11` (Windows unused import), `crates/vibe-app/tests/corporate_{fresh_slots,platform_options}.rs` (formatting).
