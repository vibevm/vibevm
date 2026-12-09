##subagent-quiet-clause

# Mode 3 Execution Packet — `WTW-05` (`+wtui` Zen Selection Mode, Centralized Selector Allowlist & `+simple` Fallback)

You are executing **Wave 5 (`WTW-05`)** of Cycle C (`vibe-tree-worktrees-2026-12`) on branch `wtw/WTW-05` rooted at `e7dc00cd6a4e387a0b86e339c9d5f3263ed1ed4b`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/CONTRACT.md` (Section 5 & Section 6)
2. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-05.md`
3. Your permitted write files below, plus read-only inspection of:
   - `crates/vibe-cli/src/commands/agent/launch/{request.rs,preview.rs,worktree_exit.rs}`
   - `crates/vibe-cli/src/commands/tree/tui/settings/ui_prefs.rs`
   - `crates/vibe-cli/src/commands/workspace_tui/worktrees/{inventory.rs,actions.rs}`
   - `crates/vibe-cli/tests/{cli_wt_agent.rs,cli_wt_files.rs}`

## Permitted Write Area (Edit ONLY These Files)
- `crates/vibe-cli/src/commands/agent/launch/worktree_mods.rs`
- `crates/vibe-cli/src/commands/files.rs`
- `crates/vibe-cli/src/commands/wt/agent.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktree_selector.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/shell.rs`
- `crates/vibe-cli/src/commands/workspace_tui/navigation.rs`
- `crates/vibe-cli/src/commands/workspace_tui/omni.rs`
- `crates/vibe-cli/src/commands/workspace_tui/quick_actions.rs`
- `crates/vibe-cli/src/commands/workspace_tui/jobs.rs`
- `crates/vibe-cli/src/commands/workspace_tui/mouse.rs`
- `crates/vibe-cli/src/commands/workspace_tui/settings_screen.rs`
- `crates/vibe-cli/src/commands/workspace_tui/files_bridge.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/input.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/render.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/treemap.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/prefs.rs`
- `crates/vibe-cli/tests/cli_wt_agent_lifecycle.rs`
- `crates/vibe-cli/tests/cli_wt_selector.rs` (NEW)

## Detailed Deliverables
1. **Wrapper Grammar & Read-Only Mode Precedence (`worktree_mods.rs`, `files.rs`, `wt/agent.rs`):**
   - In `agent/launch/worktree_mods.rs`: add an optional `selector_mode: Option<UiLaunchMode>` (reusing `UiLaunchMode` from `tree::tui::settings::ui_prefs` or a matching enum) parsed from `+simple`, `+full`, `+zen` in the contiguous launcher header.
     - Allow either order (`+wtui +simple` or `+simple +wtui`, `+wtui +full`, `+wtui +zen`).
     - Validate in `finish()`: at most one selector UI mode (reject duplicates/conflicts like `+simple +zen`), and ONLY valid alongside `+wtui` (`WorktreeTarget::Picker`; reject `+simple` without `+wtui`!).
     - Preserve `-- +simple` passthrough verbatim to native agent args, and preserve pure `--dry-run --json` short-circuit with ZERO settings writes or TUI startup!
   - In `commands/files.rs`: preserve `files::mode` for `tree/mod.rs` and `wt/mod.rs` and add a separate read-only `pub(crate) fn resolve_ui_mode(explicit: Option<UiLaunchMode>) -> Result<UiLaunchMode>` (no persistence branch!).
   - In `commands/wt/agent.rs`: behind the `--dry-run` short-circuit and before any terminal initialization, resolve the `+wtui` backend:
     - explicit `+simple` → legacy `vibe_wt::picker::run_picker`
     - explicit `+full` → `workspace_tui::run_worktree_selector(donor_root, ShellMode::Full, originating_common, env.offline)`
     - explicit `+zen` → `workspace_tui::run_worktree_selector(donor_root, ShellMode::Zen, originating_common, env.offline)`
     - else resolved `default_mode == Simple` → legacy `vibe_wt::picker::run_picker`
     - else → `workspace_tui::run_worktree_selector(donor_root, ShellMode::Zen, originating_common, env.offline)`
   - Enforce all existing unattended/quiet/JSON/plain guards; check stdin + stdout TTY for the workspace selector (keeping stdin + stderr TTY for legacy picker!).
   - On `Ok(Some(selected_path))`: revalidate `Target::Existing` against the original donor repository and proceed with the exact unchanged `WorktreeLease` + PROP-076 launch path!
   - On `Ok(None)`: exit cleanly with `Ok(0)` before spawning any launcher or mutating any worktree!
2. **Inspection-Only Selector & Centralized Dispatch Allowlist (`worktree_selector.rs` + workspace_tui boundaries):**
   - Define `pub(crate) enum Purpose { Browse, SelectWorktree { originating_common: PathBuf, selected: Option<PathBuf> } }` on `WorkspaceApp` and expose `pub(crate) fn run_worktree_selector(root: PathBuf, mode: ShellMode, originating_common: PathBuf, offline: bool) -> Result<Option<PathBuf>>`.
   - Enforce a **centralized selector allowlist** at EVERY dispatch boundary when `self.is_selector()`:
     - `jobs.rs` (`submit`): refuse ALL background mutating jobs cleanly with a selector-mode notice!
     - `mod.rs` / `files_bridge.rs` / `worktrees/input.rs`: NEVER enqueue `ForegroundRequest` (`Agent`, `Editor`, `Login`), NEVER execute `FileManagerAction::RequestFsOp` (F5/F6/F7/F8 mutations blocked), NEVER open worktree mutation dialogs (`n`/`m`/`d`) or `a` (agent launch)!
     - `quick_actions.rs` / `omni.rs`: disable `WorktreeNewChild` and any mutating/job action in selector mode!
     - `mouse.rs`: block any mouse-submitted job/mutation action in selector mode!
     - `worktrees/prefs.rs` & `settings_screen.rs`: in selector mode, toolbar toggles (`v`, `h`, `c`, `z`, `[`/`]`) apply **session-only** (NEVER persisting to L1 settings on disk!) and `[7] Prefs` saving is blocked/read-only!
     - `mod.rs` (`launch`): NEVER save UI state / `DirMetaCache` or run foreground requests on selector completion; return `selected` ONLY **after** `run_tui` has completely unwound and restored terminal + Kitty keyboard state!
   - **Unambiguous Selection UX:**
     - Display clear banner & footer in EN/RU in both Zen and Full: `Select for agent · Enter choose · Esc cancel` / `Выбор для агента · Enter выбрать · Esc отмена`.
     - Unmodified `Enter` **Press** in the left Worktrees pane commits the highlighted live worktree path ONLY if it belongs to `originating_common` (refusing any foreign repository reached via Full/F1 with a clear notice!) and exits with `Control::Quit`.
     - In selector Treemap (`worktrees/treemap.rs` + `input.rs`), `Right`/`l` drills into a cluster (and `Backspace` climbs up) so `Enter` ALWAYS means choose (never accidentally launching on drill or refusing to choose a cluster worktree!).
     - `q` / unhandled `Esc` at base exits with `Ok(None)` from any tab (modal `Esc` still closes open overlays first!).
     - `p` inspects `[1] Tree`, `Ctrl+Shift+Z` / `F11` toggles Zen ↔ Full chrome while keeping `Purpose::SelectWorktree` intact!
3. Put `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");` on `worktree_selector.rs`.

## Hard Constraints
- Every `crates/vibe-cli/src/commands/workspace_tui/worktrees/*.rs` file MUST stay strictly **`< 450` physical lines**.
- Every other modified/new `src/**` file MUST stay strictly **`< 600` physical lines** (`mouse.rs < 500`).
- Do NOT touch `crates/vibe-cli/src/main.rs` or `crates/vibe-cli/src/commands/tree/tui/goldens/**`.
- Zero new raw `std::fs` / `std::env` bypasses or production `.unwrap()`.
- Zero `Co-authored-by` or AI/tool attribution. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `wtw/WTW-05`)
1. `rustfmt --edition 2024 --check` on every changed/created `.rs` file.
2. `TMPDIR=/tmp bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe wtw5_` (must run real `wtw5_` unit witnesses proving:
   - **H6:** Grammar & precedence (`+wtui +simple`, `+simple +wtui`, `+wtui +full`, `+wtui +zen`, `-- +simple` preserved, duplicate/conflict/without-`+wtui` rejected, read-only/absent `VIBE_SETTINGS` untouched on dry-run);
   - **H5:** Centralized selector allowlist blocking direct `Jobs::submit`, `quick_actions`, `mouse` job actions, `ForegroundRequest`, `Files` FS ops, persisted toolbar/Prefs writes, `WorktreeNewChild`, `n`/`m`/`d`/`a`; `Enter` choose vs `Right` treemap drill; foreign-repo rejection; `Esc`/`q` cancel returning `None`).
3. `TMPDIR=/tmp bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_selector wtw5_` (real-binary integration witnesses proving: dry-run JSON purity for `+wtui`, `+wtui +simple`, `+wtui +full`, `+wtui +zen` with read-only/absent `VIBE_SETTINGS`; non-TTY refusal; AND Unix PTY test with a recording fake launcher verifying BOTH cancel `q`/`Esc` → exit 0 with zero launcher invocation AND accept `Enter` → launcher invoked once in chosen worktree cwd AFTER terminal teardown!).
4. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe workspace_tui`
5. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe mcp_inventory`
6. `TMPDIR=/tmp cargo test -p vibe-cli --test cli_wt_agent --test cli_wt_agent_lifecycle --test cli_wt_family --test cli_wt_files --test cli_wt_selector`
7. `cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --all-targets`
8. `cargo check --target x86_64-pc-windows-gnu -p vibe-wt -p vibe-cli`
9. `git diff --exit-code ba17eab3f -- crates/vibe-cli/src/main.rs crates/vibe-cli/src/commands/tree/tui/goldens`
10. `cargo xtask fs-guard check` (verify `0 stale` and zero violations).
11. `cargo xtask conform check` (verify `0 new`).
12. `wc -l` on every modified/created file (report exact final line counts in your completion message!).

Commit cleanly on `wtw/WTW-05` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
