##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this brief and the modules you inspect. Make ZERO edits to product/source files — this is a strictly read-only Mode 1 audit!

# Mode 1 Scout 1 (Cycle B) — Shell Modes (`+full`/`+zen`/`+simple`), 7-Tab Order, Settings & `PROP-037` Colors

- **Campaign:** `vibe-files-and-shell-2026-12`
- **Write ONLY this report:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/raw/scout-1-shell-prefs-and-theme.md`
- **Read first:**
  - `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/VISION.md`
  - `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/SCOPE.md`
  - `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/BASELINE.md`

## Audit Questions (Line-Cited Evidence Required)
1. **`WorkspaceApp` shell, 7-tab order, `ShellMode::{Full, Zen}`, and Russian keymaps:**
   - Inspect `crates/vibe-cli/src/commands/workspace_tui/{mod.rs,shell.rs,chrome.rs,mouse.rs,omni.rs,help_modal.rs,persistence.rs,settings_screen.rs}`.
   - Map EVERY place that enumerates `Screen` variants or tab digits `1..5` (including tests, golden snapshots, `chrome.rs`, `shell.rs`, `search_everywhere.rs`, `search_providers.rs`, `help_modal.rs`!).
   - Show the exact clean changes to support `[1] Tree [2] Worktrees [3] Files [4] Repos [5] Network [6] Contribute [7] Prefs`, `ShellMode::{Full, Zen}` (hiding the 1-row chrome bar in `Zen`, auto-escalating `Zen → Full` on any cross-tab action), `Ctrl+Shift+Z` / `Ctrl+Shift+Я` (+ `Alt+Z` / `Alt+Я` / `F11` fallbacks and Kitty keyboard enhancement push/pop lifecycle in `workspace_tui/mod.rs`), and EN/RU physical-key normalization.
2. **Unified `default_mode` (`full | zen | simple`) & `[7] Prefs` Worktrees/Color settings:**
   - Inspect `crates/vibe-cli/src/commands/prefs/tui/**`, `crates/vibe-cli/src/commands/tree/tui/settings.rs` (+ `settings/store.rs`), `crates/vibe-cli/src/cli/{command.rs,tree.rs,wt.rs}`, `crates/vibe-cli/src/commands/tree/mod.rs`, `crates/vibe-cli/src/commands/wt/mod.rs`.
   - How does `[7] Prefs` currently organize pages, persist settings, and validate unsaved changes? Show the exact cleanest home for:
     - `default_mode` (`full | zen | simple`),
     - Worktrees color settings (`color_heuristic: bool`, `monochrome_role`, default view mode for Cycle C `auto|list|bricks|treemap`, `family_mode: bool`).
   - Show how CLI `+full` / `+zen` / `+simple` and `--default-mode full|zen|simple` should parse cleanly on `vibe tree`, `vibe files`, `vibe wt` / `vibe worktree` without clashing with `clap` subcommands or `mcp_inventory` tests!
3. **`+simple` picker escalation (`crates/vibe-wt/src/picker/**`):**
   - Inspect `crates/vibe-wt/src/picker/{mod.rs,model.rs,render.rs}`, `cli/dispatch.rs`, `cli/dispatch/selection.rs`.
   - Design `PickerOutcome::OpenFull(PathBuf)` triggered by `[F]` / `Ctrl+Shift+Z` (`Ctrl+Shift+Я`) inside the minimal picker so `vibe wt` hands off seamlessly into `WorkspaceApp` (`Worktrees +full`), and standalone `vwt` delegates via sibling `vibe wt +full` (preserving zero `vibe-cli` dependency and `--no-default-features`!).
4. **`PROP-037` Color & Glyph Extensions:**
   - Inspect `crates/vibe-cli/src/commands/tree/tui/theme/{mod.rs,palette.rs,glyphs.rs,tier.rs}` and `palettes/{mod.rs,catppuccin.rs,misanthropic.rs,rose_pine.rs}`.
   - Design `Role::VibeOrange`, an 8-hue rainbow palette per `Palette` (adapted for dark & light themes + 256-color + 16-color fallback), perceptual HSL/OKLCH shade-ramp helper for family children, monochrome accent helper, and new `Glyphs` fields (`vibe_folder`, `wt_stripe`, `wt_branch`, `wt_primary` rich & Tier 0 ASCII) — respecting ALL `PROP-037` invariants and golden tests!

## Output Format
Write a concise, line-cited Markdown report to `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/raw/scout-1-shell-prefs-and-theme.md` separating **Observed (line-cited)** from **Proposed Design** and **Decisions**. Call `worker_done` with `reportPath`.

Placement: this machine (local), the user named it.
