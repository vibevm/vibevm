# VFS-02 — `PROP-037` 7-Palette Rainbow & VibeOrange Theme + Unified `UiMode` / `Worktrees` Settings

Outcome: All 7 shipped `PROP-037` palettes implement `Role::VibeOrange` and `Palette::rainbow(&self) -> &[Rgb; 8]` (preserving every locked base/derived color unchanged); `Theme::worktree_accent(slot, child_step, policy)` computes contrast-checked OKLCH gamut-clamped shades + T2/T1/T0 projections + monochrome override; `Glyphs::{rich, ascii}` add `vibe_folder`, `wt_stripe`, `wt_branch`, `wt_primary` (strict ASCII at Tier 0); unified user settings (`vibe.ui.default_mode`, `vibe.worktrees.{color_heuristic, monochrome_role, default_view, family_mode}`) are registered in `tree/tui/settings/` with a fallible L1 CLI writer (reporting L2/L3 shadow overrides!) and surfaced in `[7] Prefs` (with `P/settings.rs` count assertions updated intentionally and all 5 bare-Tree goldens preserved byte-for-byte!).
Write:   `crates/vibe-cli/src/commands/tree/tui/theme/**`, `crates/vibe-cli/src/commands/tree/tui/settings.rs`, `crates/vibe-cli/src/commands/tree/tui/settings/**`, `crates/vibe-cli/src/commands/prefs/tui/**`, `crates/vibe-cli/src/commands/prefs/mod.rs`
Check:   `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe vfs2_ && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe tree::tui::snapshot && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe prefs::tui && cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe && cargo xtask fs-guard check && cargo xtask conform check`
State:   accepted 751c207f0, packets 1/6, failed checks 0/2
Note:    Depends on: VFS-01. Spec: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL`. Keep EVERY modified/new file strictly `< 600` lines (`settings.rs` is already 571 lines — put new schema & fallible L1 setter in sibling `settings/ui_prefs.rs`!).

## Required Implementation Details (Post-Gate F)
1. **`PROP-037` Theme & Glyphs (`crates/vibe-cli/src/commands/tree/tui/theme/**`):**
   - Append `Role::VibeOrange` at the end of `Role` (without reordering prior discriminants!) and populate across ALL 7 palettes (`rose_pine`, Catppuccin `mocha`/`macchiato`/`frappe`/`latte`, `misanthropic` dark/light) plus T1 ANSI mapping. Never alter existing locked base/derived values!
   - Add `fn rainbow(&self) -> &[Rgb; 8]` to `Palette` (with a sensible default for external palettes, overridden cleanly on all 7 shipped palettes with dark/light-appropriate 8-hue tables!).
   - Put OKLCH gamut-clamped perceptual shade ramp + `WorktreeColorPolicy` + `Theme::worktree_accent(slot: u64, child_step: u8, policy: &WorktreeColorPolicy) -> Style` in a focused sibling `theme/worktree_color.rs` (`< 240` lines): T3 RGB, T2 xterm cube, T1 explicit light/dark-aware ANSI table, T0 `Color::Reset`; monochrome mode resolves allowlisted semantic role via `Theme::color`.
   - Extend `Glyphs::{rich, ascii}` with `vibe_folder` (`"◧"`/`"V"`), `wt_stripe` (`"▎"`/`"|"`), `wt_branch` (`"⎇"`/`"Y"`), `wt_primary` (`"★"`/`"*"`). Keep `tree/tui/snapshot` 5 bare-Tree goldens byte-identical!
2. **Unified Settings Schema & `[7] Prefs` (`tree/tui/settings/ui_prefs.rs` + `prefs/tui/**`):**
   - Register 5 `Scope::User` keys in `tree/tui/settings/ui_prefs.rs` (`< 260` lines) wired into `builtin_schema`:
     - `vibe.ui.default_mode` = `full | zen | simple` (default `full`)
     - `vibe.worktrees.color_heuristic` = `bool` (default `true`)
     - `vibe.worktrees.monochrome_role` = `accent | vibe-orange | love | gold | foam | rose` (default `accent`)
     - `vibe.worktrees.default_view` = `auto | list | bricks | treemap` (default `auto`)
     - `vibe.worktrees.family_mode` = `bool` (default `true`)
   - Expose typed `UiLaunchMode`, `WorktreeViewMode`, `WorktreePrefs`, `read_ui_prefs(...)`, and a **fallible** `write_default_mode_l1(paths, mode: UiLaunchMode) -> Result<ModeWriteOutcome>` (preserving unrelated keys, returning write errors rather than swallowing them, and reporting `shadowed_by: Option<Layer>` if L2/L3 overrides L1!).
   - Wire into `prefs/tui/settings.rs` (`Appearance → Startup mode` + new `Worktrees` group with `Color` and `View` leaves, EN/RU labels, closed-set radio controls in `form/control.rs`), updating `prefs/tui/settings.rs` declaration/leaf/root count assertions deliberately!
3. **Bounded Witness Tests (`--bin vibe vfs2_`):**
   - `vfs2_all_seven_palettes_four_tiers_vibe_orange_rainbow_shades_contrast_and_ascii_tier0` (asserts all 7 palettes × 4 tiers, locked colors unchanged, stable slot ordering, bounded dark/light shade direction + contrast, and `is_ascii()` for all 4 Tier 0 glyphs!)
   - `vfs2_monochrome_policy_uses_selected_semantic_role`
   - `vfs2_ui_and_worktree_prefs_round_trip_l1_failure_and_l2_shadow_reporting` (asserts all 5 effective defaults through Prefs, CLI setter preserves siblings, fails cleanly on unwritable L1, and reports when L2/L3 shadows L1!)
