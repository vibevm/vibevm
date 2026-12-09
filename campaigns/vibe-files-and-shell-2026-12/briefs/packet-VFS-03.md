##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area (plus read-only inspection of `crates/vibe-cli/src/commands/tree/tui/theme/**`, `crates/vibe-cli/src/commands/tree/tui/settings/ui_prefs.rs`, and `crates/vibe-wt/src/family/{model.rs,store.rs}` for exact public APIs).

# Mode 3 Bounded Executor Packet — `VFS-03` (7-Tab `WorkspaceApp`, `ShellMode::{Full, Zen}`, EN/RU Keys, `DirMetaCache`, `AsyncDirProber` & `[2] Worktrees` Bridge)

- **Campaign:** `vibe-files-and-shell-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-03.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`
- **Branch:** `vfs/VFS-03` (branched from merged Wave 1 + Wave 2 `main`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-cli/src/commands/workspace_tui/**`
  - `crates/vibe-cli/src/commands/prefs/tui/spot_render.rs`
- **Zero edits outside your Write Area!** Do NOT edit `crates/vibe-wt/**`, `main.rs`, `cli/**`, `tree/tui/goldens/**`, or `commands/init/mod.rs`.

## Wave 1 & Wave 2 APIs Already Landed on `main`
- **`vibe_wt::family::FamilyStore` (`VFS-01`):** `FamilyStore::new(common).read()` is hardened with no-follow-at-open + 1 MiB + 1 byte cap + regular-file verification, completely lock-free on reads!
- **`PROP-037` Theme & `ui_prefs` (`VFS-02`):**
  - `Role::VibeOrange`, `Palette::rainbow(&self) -> &[Rgb; 8]`, `Glyphs::{vibe_folder, wt_stripe, wt_branch, wt_primary}`.
  - `Theme::worktree_accent(&self, slot: u64, child_step: u8, policy: &theme::worktree_color::WorktreeColorPolicy) -> Style` (`WorktreeColorPolicy::from(WorktreePrefs)`).
  - `tree::tui::settings::ui_prefs::{UiLaunchMode, MonochromeRole, WorktreeViewMode, WorktreePrefs, read_ui_prefs(&ResolvedPrefs) -> (UiLaunchMode, WorktreePrefs), write_default_mode_l1(&prefs::LayerPaths, UiLaunchMode) -> Result<ModeWriteOutcome>}`.

## Standing Rules & Gate F Invariants
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `vfs/VFS-03` (e.g. `feat(vibe-cli): add 7-tab Zen shell, DirMetaCache prober, and Worktrees bridge`). **NEVER run `git push`.**
3. **Strict `< 600`-line budget:**
   - `crates/vibe-cli/src/commands/workspace_tui/mod.rs` is 505 lines — extract its inline tests (`:365-505`) into `workspace_tui/shell_tests.rs` first!
   - Put screen catalogue + `ShellMode` + `NavIntent` + EN/RU key matcher in `workspace_tui/screens.rs` (`< 220` lines).
   - Put `DirMetaCache` in `workspace_tui/tui_store/dir_meta_cache.rs` (`< 280` lines), `AsyncDirProber` in `workspace_tui/dir_prober/{mod.rs,phase_a.rs,phase_b.rs}` (each `< 260` lines), and `[2] Worktrees` bridge in `workspace_tui/worktrees/mod.rs` (`< 280` lines).
   - EVERY modified and new `.rs` file MUST stay **strictly `< 600` lines** after formatting!
   - Every new module MUST carry `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL")`.
4. **Backward Compatibility & Critical Behavioral Requirements (Gate F #2, #4, #5):**
   - **KEEP** public `workspace_tui::{Screen, run, run_at, run_with_tree}` signatures intact so external callers (`registry`, `tg`, `contrib`, `prefs`) compile unchanged! Add `run_with_entry(entry: LaunchEntry)` sibling for mode/path-aware launch in `VFS-04`.
   - **ONE guarded `WorkspaceApp::navigate(target: Screen, intent: NavIntent)` seam:** centralize ALL tab switches (`shell.rs`, `chrome.rs`, `mouse.rs`, `omni.rs`, `quick_actions.rs`, `settings_screen.rs`, `runtime_project.rs`). Check dirty `Settings` & target availability BEFORE mutating, prepare `NavIntent` (passing `OpenFiles { left, right }` into the Files receiver or switching project via `open_project_in_tree`), and commit screen + `Zen → Full` promotion with a localized toast ONLY when switching to a different screen! Failed/dirty transitions leave root, mode, and selection unchanged!
   - **Zen mode:** hide top chrome completely (`content = area`, clear stale chrome hits/hover!). Toggle on `Press` of `(CONTROL|SHIFT, z|Z|я|Я)`, CSI-u `(CONTROL, Z|Я)`, `(ALT, z|Z|я|Я)` (incl. `ALT|SHIFT` uppercase), `F11`, `Action::ToggleShellMode` in `F1`, and clickable chrome pill in `Full`. NEVER bind plain `Ctrl+Z`, NEVER push a duplicate Kitty stack (`rat-salsa` already owns it!), NEVER transliterate literal Cyrillic text/search/filter inputs!
   - **Generalize foreground loop:** `ForegroundRequest::{Login(..), Editor(PathBuf), Agent(PathBuf)}` cleanly exits `run_tui`, restores terminal, runs the foreground handler, and re-enters `run_tui` with invalidated probe generations!
   - **`DirMetaCache` + `AsyncDirProber`:**
     - Persisted at `<settings>/tui/dir_meta_cache.json`, schema v1, all CONTRACT:B3 fields, capped at **1,024 entries AND 2 MiB** on read & write, LRU eviction, `0600` atomic write, corrupt/unwritable degrades to empty!
     - **Phase A (zero Git subprocesses, zero locks):** bounded no-follow regular reads (`vibe.toml` `64 KiB + 1`, `.git`/`gitdir:`/`HEAD`/`commondir` `4 KiB + 1`), verified linked topology, hardened `FamilyStore::new(common).read()` ONCE per common-dir snapshot (live `HEAD` overrides stale stored branch!).
     - **Phase B:** 2 workers, bounded 64-item request/reply queues (non-blocking submit), `(pane_id, generation)` cancellation, local non-interactive `git --no-optional-locks -c core.fsmonitor=false status --porcelain=v2 --branch -z` with concrete timeout (2 s) + output cap (256 KiB) killing & reaping timed-out children; late Phase B cannot overwrite a refreshed Phase A identity even within the same generation; `AppEvent::Tick` drains ≤ 16 updates per tick!
   - **Files placeholder (`FilesBridge`):** clean seam receiving `NavIntent::OpenFiles { left, right }` so `VFS-03` tests full path transfer and `VFS-04` swaps in `FileManagerWidget` cleanly!
5. **Known pre-existing Clippy exception in `vibe-cli`:**
   - `crates/vibe-cli/src/commands/init/mod.rs:569` has a pre-existing diagnostic in untouched code. Verify **ZERO diagnostics in any modified/new file**.

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-03.md`

## Verification Gates (ALL MUST PASS BEFORE COMMIT)
1. `rustfmt --edition 2024 --check` on ALL modified and new `.rs` files.
2. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe workspace_tui`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe vfs3_`
4. `cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe`
5. `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings` (zero diagnostics in any modified/new file; note untouched `commands/init/mod.rs:569` if present).
6. `cargo xtask fs-guard check` (0 stale, 0 violations)
7. `cargo xtask conform check` (0 new findings)

If any ambiguity or blocker arises, STOP and ask via `orca orchestration ask` before committing.

## Completion Report
When all 7 gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file, key `LaunchEntry` / `NavIntent` / `DirMetaCache` / `AsyncDirProber` / `ForegroundRequest` signatures exposed for `VFS-04`, and gate counts.

Placement: this machine (local), the user named it.
