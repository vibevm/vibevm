##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area (plus read-only inspection of `crates/vibe-cli/src/commands/tree/tui/snapshot.rs` to confirm the 5 bare-Tree goldens stay untouched).

# Mode 3 Bounded Executor Packet — `VFS-02` (`PROP-037` 7-Palette Rainbow & VibeOrange Theme + Unified `UiMode` / `Worktrees` Settings)

- **Campaign:** `vibe-files-and-shell-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-02.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`
- **Branch:** `vfs/VFS-02` (branched from `bc11eb04c`; runs in parallel with disjoint `VFS-01`!)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-cli/src/commands/tree/tui/theme/**`
  - `crates/vibe-cli/src/commands/tree/tui/settings.rs`
  - `crates/vibe-cli/src/commands/tree/tui/settings/**`
  - `crates/vibe-cli/src/commands/prefs/tui/**`
  - `crates/vibe-cli/src/commands/prefs/mod.rs`
- **Zero edits outside your Write Area!** Do NOT edit `crates/vibe-wt/**`, `workspace_tui/**`, `tree/tui/goldens/**`, `main.rs`, or `commands/init/mod.rs`.

## Standing Rules & Gate F Invariants
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `vfs/VFS-02` (e.g. `feat(vibe-cli): add PROP-037 rainbow theme tokens and unified worktree UI settings`). **NEVER run `git push`.**
3. **Strict `< 600`-line budget:**
   - `crates/vibe-cli/src/commands/tree/tui/settings.rs` is ALREADY 571 lines! Put the new schema, typed enums (`UiLaunchMode`, `WorktreeViewMode`, `WorktreePrefs`, `MonochromeRole`, `ModeWriteOutcome`), and fallible L1 setter in a NEW sibling `crates/vibe-cli/src/commands/tree/tui/settings/ui_prefs.rs` (`< 280` lines) so `settings.rs` stays strictly `< 595` lines!
   - Put the OKLCH gamut-clamped perceptual shade ramp + `WorktreeColorPolicy` + `Theme::worktree_accent` in a NEW sibling `crates/vibe-cli/src/commands/tree/tui/theme/worktree_color.rs` (`< 250` lines).
   - EVERY modified and new `.rs` file MUST stay **strictly `< 600` lines** after formatting!
   - Every new module MUST carry `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL")` (or `PROP-037` scope for theme modules).
4. **`PROP-037` & Settings Requirements:**
   - Append `Role::VibeOrange` at the end of `Role` (NEVER reorder prior discriminants!) across ALL **7** shipped palettes (`rose_pine`, Catppuccin `mocha`/`macchiato`/`frappe`/`latte`, `misanthropic` dark/light) and T1 ANSI mapping. Preserve EVERY existing locked base/derived color unchanged!
   - Add `fn rainbow(&self) -> &[Rgb; 8]` on `Palette` (default for external palettes + custom dark/light-calibrated 8-hue tables for all 7 shipped palettes).
   - `Theme::worktree_accent(slot: u64, child_step: u8, policy: &WorktreeColorPolicy) -> Style`: monochrome uses allowlisted semantic role via `Theme::color`; heuristic uses `rainbow()[slot % 8]` + bounded OKLCH lightness/chroma stepping (lighter on dark themes, darker on light themes, sRGB gamut-clamped + contrast-checked against `Base`), T3 RGB, T2 cube, T1 explicit light/dark-aware ANSI table, T0 `Color::Reset`.
   - Add `vibe_folder` (`"◧"`/`"V"`), `wt_stripe` (`"▎"`/`"|"`), `wt_branch` (`"⎇"`/`"Y"`), `wt_primary` (`"★"`/`"*"`) to `Glyphs::{rich, ascii}` (`is_ascii()` on every Tier 0 token!).
   - Preserve all 5 `tree/tui/goldens/*.snap.txt` byte-for-byte!
   - Register the 5 `Scope::User` settings (`vibe.ui.default_mode`, `vibe.worktrees.color_heuristic`, `vibe.worktrees.monochrome_role`, `vibe.worktrees.default_view`, `vibe.worktrees.family_mode`) in `builtin_schema`, expose fallible `write_default_mode_l1(...) -> Result<ModeWriteOutcome>` (preserving unrelated keys, failing on I/O errors, reporting `shadowed_by` if L2/L3 overrides L1!), wire into `[7] Prefs` (`Appearance → Startup mode` + new `Worktrees` group with `Color` and `View` leaves, EN/RU labels, closed-set radio controls), and update `prefs/tui/settings.rs` count assertions deliberately!
5. **Known pre-existing Clippy exception in `vibe-cli`:**
   - `crates/vibe-cli/src/commands/init/mod.rs:569` has a pre-existing diagnostic in untouched code. Verify **ZERO diagnostics in any modified/new file**.

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-02.md`

## Verification Gates (ALL MUST PASS BEFORE COMMIT)
1. `rustfmt --edition 2024 --check` on ALL modified and new `.rs` files.
2. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe vfs2_`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe tree::tui::snapshot`
4. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe prefs::tui`
5. `cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe`
6. `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings` (zero diagnostics in any modified/new file; note untouched `commands/init/mod.rs:569` if present).
7. `cargo xtask fs-guard check` (0 stale, 0 violations)
8. `cargo xtask conform check` (0 new findings)

If any ambiguity or blocker arises, STOP and ask via `orca orchestration ask` before committing.

## Completion Report
When all 8 gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file, public theme & `ui_prefs` API signatures exposed for `VFS-03`/`VFS-04`, and gate counts.

Placement: this machine (local), the user named it.
