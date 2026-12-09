# VFS-01 — Bounded `FamilyStore::read()`, `+simple` Picker Escalation & `vwt` Mode Forwarding

Outcome: `FamilyStore::read()` uses no-follow-at-open + regular-file verification + `1 MiB + 1` read cap (remaining lock-free on reads) and `FamilyStore` writes reject serialized payloads exceeding `1 MiB` before persist; `vibe-wt` picker adds `PickerOutcome::OpenFull(PathBuf)` triggered in `Nav` by `[F]` (`f`/`F`/`а`/`А`) or Zen/Full chords with balanced stderr Kitty enhancement push/pop; `HostHooks.open_full` dispatches AFTER picker drops its terminal guard (all host + `standalone_dispatch.rs` literals updated cleanly); standalone `vwt` forwards `+full`/`+zen`/`--default-mode` and `OpenFull` via validated sibling `vibe` while running `+simple` locally, green under default, `--no-default-features`, `cargo check -p vibe-cli --bin vibe`, `fs-guard`, and `conform`.
Write:   `crates/vibe-wt/src/family/store.rs`, `crates/vibe-wt/src/picker/**`, `crates/vibe-wt/src/cli/{mod.rs,dispatch.rs,dispatch/selection.rs,agent_forward.rs}`, `crates/vibe-wt/src/main.rs`, `crates/vibe-wt/tests/{standalone_dispatch.rs,vfs_picker_and_store.rs}`, `crates/vibe-cli/src/commands/wt/{mod.rs,agent.rs}`
Check:   `bash tools/cargo-test-ran.sh -p vibe-wt --lib vfs1_ && bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib vfs1_ && bash tools/cargo-test-ran.sh -p vibe-wt --test vfs_picker_and_store vfs1_ && cargo test -p vibe-wt && cargo test -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe && cargo xtask fs-guard check && cargo xtask conform check`
State:   accepted b37b8b05d, packets 1/6, failed checks 0/2
Note:    Depends on: VFS-00 (`bc11eb04c`). Spec: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL`. Zero `unsafe`, zero new Cargo deps, every touched/new file strictly `< 600` lines.

## Required Implementation Details (Post-Gate F)
1. **No-follow-at-open bounded `FamilyStore` read & write cap (`crates/vibe-wt/src/family/store.rs`):**
   - Open `family.json` with OS no-follow flags (`O_NOFOLLOW` on Unix / `FILE_FLAG_OPEN_REPARSE_POINT` on Windows — matching `family/lock.rs:55-62`!), verify opened `file.metadata()?.is_file()` (rejecting directories, FIFOs, sockets, symlinks/reparse points!), and read at most `1_048_576 + 1` bytes via `File::take` (rejecting overflow with clear error) — NEVER creating or acquiring `family.lock` during reads!
   - Before persisting in `store.rs`, reject any serialized `family.json` exceeding `1_048_576` bytes so a mutation can never produce a document its own reader rejects!
2. **`+simple` Picker Escalation (`crates/vibe-wt/src/picker/{mod.rs,model.rs,render.rs}`):**
   - Add `PickerOutcome::OpenFull(PathBuf)` (updating exhaustive matches in `selection.rs` and confirming `vibe-cli/src/commands/wt/agent.rs:223-227` declines escalation cleanly!).
   - In `Nav` mode only (never stealing typing in `Query`/`Name` or overriding `Confirm`!, ignoring `Repeat`/`Release`!): on fresh `Press` of `f`/`F`/`а`/`А`, `(CONTROL|SHIFT, z|Z|я|Я)`, CSI-u `(CONTROL, Z|Я)`, `(ALT, z|Z|я|Я)` (incl. `ALT|SHIFT` uppercase), or `F11`, emit `PickerOutcome::OpenFull(selected_path)` if a row is highlighted (empty selection shows a clear status hint, never guesses a path!). Update footer hint to advertise `[F] Full`.
   - Inside `cfg(feature = "tui")` `picker/render.rs`: push Kitty keyboard enhancement flags on stderr after alternate-screen entry (recording whether push succeeded) and pop once on exit/unwind before leaving alternate screen!
3. **`HostHooks.open_full` & Standalone `vwt` Mode Forwarding (`cli/dispatch.rs`, `cli/dispatch/selection.rs`, `cli/agent_forward.rs`, `main.rs`, `tests/standalone_dispatch.rs`, `vibe-cli/src/commands/wt/mod.rs`):**
   - Add `pub open_full: Option<&'a dyn Fn(&Path) -> WtResult<()>>` to `HostHooks` and update ALL literals (`HostHooks::default()`, `crates/vibe-wt/tests/standalone_dispatch.rs:179-184`, and `crates/vibe-cli/src/commands/wt/mod.rs` with `open_full: None` for now — `VFS-04` wires it to `WorkspaceApp`!).
   - In `selection::pick`: handle `PickerOutcome::OpenFull(path)` AFTER `run_picker` drops its terminal guard by invoking `hooks.open_full` (zero switch, zero `cd` directive, zero hooks, zero hydration!).
   - In standalone `vwt` `main.rs` + `agent_forward.rs`: wire `open_full` to validated sibling `vibe wt -C <path> +full` (with `VIBE_VWT_DELEGATED` loop guard; clear error if sibling missing); detect top-level `vwt [global flags] (+full|+zen|--default-mode <m>)` and forward to sibling `vibe wt ...`; let `vwt +simple` run local picker directly without requiring sibling!
4. **Bounded Witness Tests (`vfs1_` prefix):**
   - `--lib vfs1_` (default & `--no-default-features`):
     - `vfs1_family_store_read_rejects_oversized_symlink_special_and_write_overflow_without_lock`
     - `vfs1_picker_nav_emits_open_full_handles_empty_query_name_confirm_and_ignores_repeat` (under `cfg(feature = "tui")`)
   - `crates/vibe-wt/tests/vfs_picker_and_store.rs` (`< 380` lines):
     - `vfs1_vwt_forwards_plus_full_zen_and_default_mode_with_loop_guard`
     - `vfs1_vwt_missing_sibling_reports_actionable_error_and_plus_simple_runs_locally`
     - `vfs1_open_full_hook_fires_with_selected_path_and_zero_switch_side_effects`
