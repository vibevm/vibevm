##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area (plus read-only inspection of `crates/vibe-cli/src/commands/tree/tui/theme/**`, `crates/vibe-cli/src/commands/tree/tui/settings/ui_prefs.rs`, `crates/vibe-cli/src/commands/tree/tui/ui/{data_table.rs,danger_modal.rs,hit_map.rs}`, `crates/vibe-reflink/src/lib.rs`, `crates/vibe-safefs/src/lib.rs`, and `crates/vibe-wt/src/family/model.rs`).

# Mode 3 Bounded Executor Packet — `VFS-04` (Encapsulated `FileManagerWidget` MC, `[3] Files`, `vibe files` & Launch Mode CLI)

- **Campaign:** `vibe-files-and-shell-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-04.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`
- **Branch:** `vfs/VFS-04` (branched from Wave 3 `432030021`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-cli/src/main.rs` (EXACT 1-line `Command::Files` arm → 594 lines < 600!)
  - `crates/vibe-cli/src/cli.rs`
  - `crates/vibe-cli/src/cli/command.rs`
  - `crates/vibe-cli/src/cli/inspect.rs`
  - `crates/vibe-cli/src/cli/wt.rs`
  - `crates/vibe-cli/src/cli/files.rs` (NEW)
  - `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`
  - `crates/vibe-cli/src/command_progress.rs`
  - `crates/vibe-cli/src/commands/mod.rs`
  - `crates/vibe-cli/src/commands/files.rs` (NEW)
  - `crates/vibe-cli/src/commands/tree/mod.rs`
  - `crates/vibe-cli/src/commands/wt/mod.rs`
  - `crates/vibe-cli/src/commands/workspace_tui/**`
  - `crates/vibe-cli/tests/cli_wt_files.rs` (NEW integration suite)
- **Zero edits outside your Write Area!** Do NOT edit `crates/vibe-wt/**`, `tree/tui/goldens/**`, or `commands/init/mod.rs`.

## Wave 1–3 APIs Already Landed on `main` (`432030021`)
- `workspace_tui`:
  - `run_with_entry(LaunchEntry { screen, mode, root, selected, offline, intent })`
  - `WorkspaceApp::navigate(Screen, NavIntent::{Plain, OpenFiles { left, right }, FocusWorktree { common_dir, path }, OpenProject(PathBuf), Select(Target)}) -> bool`
  - `DirMetaCache::{load, save, get, insert}`, `AsyncDirProber::{submit(pane: u8, generation: u64, listing: Listing) -> bool, drain(cache, on) -> bool, invalidate()}`
  - `ForegroundRequest::{Login(PendingAction), Editor(PathBuf), Agent(PathBuf)}`
- `tree::tui::theme`: `Role::VibeOrange`, `Theme::worktree_accent(slot, child_step, policy)`, `Glyphs::{vibe_folder, wt_stripe, wt_branch, wt_primary}`.
- `tree::tui::settings::ui_prefs`: `UiLaunchMode`, `WorktreePrefs`, `read_ui_prefs`, `write_default_mode_l1(&prefs::LayerPaths, UiLaunchMode) -> Result<ModeWriteOutcome>`.
- `vibe_wt::HostHooks.open_full: Option<&'a dyn Fn(&Path) -> WtResult<()>>`.

## Standing Rules & Critical Gate F Invariants
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `vfs/VFS-04` (e.g. `feat(vibe-cli): add encapsulated Files manager and unified launch-mode CLI`). **NEVER run `git push`.**
3. **Strict line budgets (Gate F #7):**
   - EVERY `.rs` file under `crates/vibe-cli/src/commands/workspace_tui/file_manager/**` MUST stay **strictly `< 450` lines** after formatting! (Split pure safety guards into `ops_guard.rs` and tests into `tests.rs` as needed!)
   - `crates/vibe-cli/src/main.rs` MUST stay **strictly `< 600` lines** (`594` lines with the 1-line `Command::Files(args) => commands::files::run(&ctx, args, cli.offline),` arm!).
   - EVERY other modified or new `.rs` file (including `tests/cli_wt_files.rs`) MUST stay **strictly `< 600` lines**!
   - Every new module under `crates/vibe-cli/src/**` MUST carry `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL")`.
   - Zero triple backticks or `use clap::Parser` in any clap doc comments (`mcp_inventory_worktree_help_has_no_rustdoc_even_on_hidden_leaves` must stay green!).
4. **Strict Encapsulation & Safety Requirements (B4, Gate F #3 & #6):**
   - `file_manager/` MUST NOT import `WorkspaceApp` or `Screen`; it supports `FileManagerMode::{SinglePane, DualPane}` and communicates outward ONLY via `FileManagerAction`!
   - `F3` viewer: off-thread bounded `64 KiB + 1` regular-file read, NUL/binary detection, ANSI/control stripping, scrollable, `Esc` returns to exact row.
   - `F4` external editor (`$VISUAL` then `$EDITOR`, executable + argv, NO shell interpolation): on `Screen::Files`, `F4`–`F8` MUST take precedence over global `F4` screen-cycling! Runs via `ForegroundRequest::Editor` between `run_tui` sessions, invalidating probe generations on return.
   - `F5` copy: reject self/descendant/overlapping multi-selection, default no-clobber (existing dir = conflict, NO implicit merge!), stage into private sibling on destination volume via `vibe-reflink` `LinkMode::Auto` (symlinks preserved verbatim, special files rejected), publish via pinned no-replace, clean up staging on failure, report `CoW ✓` (`CoW OK` on ASCII) ONLY on confirmed reflink/clone counts!
   - `F6` move/rename: same-volume no-replace rename refusing occupied target & `EXDEV` preserving source, enforcing the exact same live worktree/admin guard as `F8`!
   - `F7` mkdir: validate one single native component (reject `/`, `..`, absolute/drive), pinned-parent exclusive create!
   - `F8` delete: `DangerModal` (`deny`/`Esc` default) + live execution-time revalidation against **fresh read-only Git inventory + descendant `.git`/admin scan** (NEVER trusting `DirMetaCache` alone!); refuses primary, linked, unmanaged, locked/prunable worktrees, their ancestors, nested repos, and `.git`/common admin dirs (directing to `vwt remove`); unlinks leaf symlinks/junctions without recursing into targets!
   - Pre-dispatch CLI (`cli.rs`, `cli/files.rs`, `cli/wt.rs`, `cli/inspect.rs`): preserve raw `OsString` / `--` delimiter provenance so `vibe files -- +zen` opens path `+zen`, `vibe files +simple dir1 dir2` rejects second pane with `+full/+zen` hint, bare `vibe wt` / `vibe wt -C <path> +full|+zen|+simple` / `vibe worktree` / `vibe tree +zen|+full|+simple` / `--default-mode full|zen|simple` all work consistently (and reject `--default-mode` combined with `+mode` or mutation verbs!).
   - Wire `HostHooks.open_full` in `commands/wt/mod.rs` to launch `WorkspaceApp` at `(Screen::Worktrees, ShellMode::Full, selected_path)`!
5. **Known pre-existing Clippy exception in `vibe-cli`:**
   - `crates/vibe-cli/src/commands/init/mod.rs:569` has a pre-existing diagnostic in untouched code. Verify **ZERO diagnostics in any modified/new file**.

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-04.md`

## Verification Gates (ALL MUST PASS BEFORE COMMIT)
1. `rustfmt --edition 2024 --check` on ALL modified and new `.rs` files.
2. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe vfs4_`
4. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_files vfs4_`
5. `cargo test -p vibe-cli --test cli_wt_files --test cli_wt_family --test cli_wt_agent --test cli_wt_parity`
6. `cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe`
7. `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings` (zero diagnostics in any modified/new file; note untouched `commands/init/mod.rs:569` if present).
8. `cargo xtask fs-guard check` (0 stale, 0 violations)
9. `cargo xtask conform check` (0 new findings)

If any ambiguity or blocker arises, STOP and ask via `orca orchestration ask` before committing.

## Completion Report
When all 9 gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file (proving every `file_manager/**` file `< 450` and `main.rs` `< 600`!), and gate counts.

Placement: this machine (local), the user named it.
