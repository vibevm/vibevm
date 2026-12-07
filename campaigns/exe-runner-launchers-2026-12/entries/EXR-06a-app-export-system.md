# Entry EXR-06a — `crates/vibe-app` Script-Free OS Export, System-Wide Launchers & Lifecycle Refresh

**Wave:** W3 | **Crate:** `crates/vibe-app` | **Depends On:** `EXR-05`

## Goal
Upgrade `vibe-app::export` to emit script-free `exe-runner` launchers across Linux, Windows, and macOS (zero macOS `#!/bin/sh`, zero Windows PowerShell `WScript.Shell`), add system-wide launcher scope (`LauncherScope::{User, System}`) covering OS menu + system CLI paths with fail-closed `PermissionDenied` preflight, store runner/system-export receipts in `applications/runners.toml` (keeping `vibe-app-exported/1` JTD schema untouched!), fix silent removal error swallowing in `export.rs`, and refresh direct launchers on `update -g` / `rollback` / `storage move`.

## Allowed Files
- `crates/vibe-app/src/lib.rs` (re-export any new public export/scope types)
- `crates/vibe-app/src/error_runners.rs` + `crates/vibe-app/src/codes.rs` (new system-launcher permission/removal error variants)
- `crates/vibe-app/src/export.rs`
- `crates/vibe-app/src/export/entries.rs`
- `crates/vibe-app/src/export/plan.rs`
- `crates/vibe-app/src/export/system_paths.rs` (new submodule — keeps `export.rs` & `plan.rs` ≤600 lines)
- `crates/vibe-app/src/export/runner_emit.rs` (new submodule for `exe-runner` emission, macOS `.app` bundle + `.icns`, Windows Start Menu `.exe` + `.rsrc` icon cascade, Linux `.desktop` → `exe-runner`)
- `crates/vibe-app/src/runners/receipts.rs` (record exported runner & system CLI receipts alongside wrapper receipts — keeping `vibe-app-exported/1` JTD schema 100% untouched!)
- `crates/vibe-app/src/catalog/carry.rs` (trigger direct-launcher refresh alongside `export::rekey`)
- `crates/vibe-app/src/storage/relocate.rs` (refresh direct exported launchers after successful `storage move`)
- `crates/vibe-app/src/operations/remove.rs` (ensure uninstall cleans up & surfaces system-scope removal errors instead of silent discard)

## Required Behaviour
1. **Backward-compatible `SystemTargets` / `ExportRequest` API (keeps `vibe-cli` compiling green in Wave 3!):**
   - Keep existing `SystemTargets` fields/constructors intact and add additive builder/fields (`system_menu_root: Option<PathBuf>`, `system_cli_dir: Option<PathBuf>`, `scope: LauncherScope`, `mode: LauncherMode`) via a new `ExportOptions` or additive `Default` methods so `crates/vibe-cli/src/commands/app/export.rs` compiles without breakage until Wave 4 wires the CLI flags!
2. **Script-free OS launchers (direct execution by default, `LauncherMode::Binary`):**
   - **macOS (`~/Applications/<Name>.app` or `/Applications/<Name>.app`):**
     - `Contents/MacOS/vibe-launcher` is a pure-Rust ad-hoc signed `exe-runner` Mach-O binary (`target`, fixed `args`, expanded `env`, `working_directory`, `path_prepend`) — **ZERO `#!/bin/sh` script!**
     - `Contents/Resources/icon.icns` generated via pure-Rust icon cascade (explicit icon → clone from target `.app` → none/default).
     - `Contents/Info.plist` retains `VibeKey` and `VibeHome` markers.
   - **Windows (`%APPDATA%\...\Start Menu\Programs\[<group>\]<Name>.exe` or `%ProgramData%\...\Start Menu\Programs\[<group>\]<Name>.exe`):**
     - Direct `exe-runner` `.exe` with `gui = (launcher.kind == LauncherKind::Gui)` (PE `Subsystem`: `WINDOWS` for GUI, `CONSOLE` for CLI/TUI) and pure-Rust PE `.rsrc` icon via the 3-step icon cascade (**ZERO PowerShell `WScript.Shell` COM!**).
   - **Linux:**
     - User scope: `$XDG_DATA_HOME/applications/vibe-<slug>.desktop` with `Exec=` pointing to `<home>/applications/launchers/<slug>` (`exe-runner`).
     - System scope: `/usr/local/share/applications/vibe-<slug>.desktop` (+ icons under `/usr/local/share/icons/hicolor/`) with `Exec=` pointing to `/usr/local/libexec/vibevm/<slug>` (`exe-runner`), AND public CLI commands emitted at `/usr/local/bin/<cmd>` (`exe-runner`).
   - **System CLI paths (pinned):**
     - Linux: `/usr/local/bin/<cmd>`
     - macOS: `/usr/local/bin/<cmd>`
     - Windows: `%ProgramData%\vibevm\bin\<cmd>.exe`
   - When `LauncherMode::Script` is explicitly requested, emit the lossless managed script (`.sh` / `.cmd`) instead of `exe-runner`.
3. **System-wide launchers (`LauncherScope::{User, System}`):**
   - System roots supplied via `SystemTargets` / `ExportOptions` (resolved in CLI `facts.rs` — NEVER ambient `std::env::var` inside gated `vibe-app`!).
   - **Fail-closed preflight:** Before writing ANY file or updating `exported.json`/`runners.toml`, test directory creation/write capability on every target system directory; on `PermissionDenied`, return `RunnerError::SystemPermissionDenied { path }` advising an elevated shell or `--no-system-launcher`. NEVER spawn `sudo` / `pkexec` / UAC!
   - **Pragmatic `$HOME/opt` rule:** Do NOT emit noisy warnings when a system-wide launcher targets a binary under `~/.vibe/opt`.
   - **Receipts:** Record exact `scope`, `format`, `sha256`, `binary_path`, and `cli_paths` in `applications/runners.toml` (leaving `vibe-app-exported/1` `exported.json` JTD schema untouched!).
   - **Fix silent removal errors (`export.rs:324-328`):** Never swallow `PermissionDenied` with `let _ = fs::remove_file(...)`; return/report exact path and elevation guidance on removal failure.
4. **Lifecycle refresh on `update -g`, `rollback`, `storage move`:**
   - Re-emit direct `exe-runner` targets from `runners.toml` when an installation's `app_root` changes on `update`/`rollback` (`catalog/carry.rs`) or `storage move` (`storage/relocate.rs`), surfacing a clear actionable notice if a system-scope launcher requires elevated refresh.
5. **`gated_pub_doctest` compliance:** Every new `pub struct`, `pub enum`, and `pub fn` in `vibe-app` MUST have a compiled rustdoc example.

## Red-at-Baseline Acceptance Checks
- `bash tools/cargo-test-ran.sh -p vibe-app --lib export::runner_emit`
- `bash tools/cargo-test-ran.sh -p vibe-app --lib export::system_paths`
  - Required tests:
    - `macos_app_export_writes_adhoc_signed_exe_runner_not_shell_script`
    - `windows_start_menu_export_emits_exe_runner_without_powershell`
    - `system_scope_preflight_fails_closed_on_read_only_dir_before_any_write`
    - `remove_system_surfaces_permission_denied_instead_of_silently_ignoring`
    - `storage_move_refreshes_exported_direct_exe_runner_target`

## Regression / Structural Gates
- `cargo test -p vibe-app --lib` & `cargo test -p vibe-app --doc`
- `cargo check -p vibe-cli`
- Every modified/added `src/*.rs` file ≤ 600 lines; ZERO `.unwrap()`/`.expect()` in `src/`.
