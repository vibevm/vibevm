# Entry EXR-06b — `crates/vibe-app` Bidirectional `binary <-> script` Converter & `proxies.toml` Schema 2

**Wave:** W3 | **Crate:** `crates/vibe-app` | **Depends On:** `EXR-06a`

## Goal
Implement lossless bidirectional `binary <-> script` conversion across all managed surfaces (in-payload `StepKind::Wrapper` binaries, OS-exported launchers, `<settings>/opt/bin` proxies, and standalone `--path` files), upgrade `proxies.toml` to schema 2 (backward-compatible with schema 1) so BOTH `sync_captured` AND `proxies::upgrade::before_publication` respect converted script proxies without clobbering or `ForeignProxy` errors, and expose the `runners::{convert, inspect, create}` library API for `vibe-cli`.

## Allowed Files
- `crates/vibe-app/src/lib.rs` (re-export `runners::{convert, inspect_path, create_standalone, ...}`)
- `crates/vibe-app/src/error_runners.rs` + `crates/vibe-app/src/codes.rs` (`ForeignLauncher`, `ModifiedLauncher`, etc.)
- `crates/vibe-app/src/proxies.rs`
- `crates/vibe-app/src/proxies/ownership.rs`
- `crates/vibe-app/src/proxies/upgrade.rs` (CRITICAL: skip overwriting recorded `format = "script"` proxies during protocol upgrade!)
- `crates/vibe-app/src/proxies/script_proxy.rs` (new submodule for generating/recognising managed script proxies in `opt/bin`)
- `crates/vibe-app/src/runners/convert.rs` (new submodule)
- `crates/vibe-app/src/runners/mod.rs` (wire `convert`, `inspect_path`, `create_standalone`)
- `crates/vibe-app/src/runners/receipts.rs`

## Required Behaviour
1. **`proxies.toml` Schema 2 (backward-compatible with Schema 1):**
   - Existing `schema = 1` files load cleanly with `format = Binary`.
   - New optional field `format = "binary" | "script"` on each `[[proxy]]` entry (schema 2 written when any proxy uses `script`, schema 1 preserved when all are `binary`).
   - `sync_captured` (`proxies.rs`) AND `before_publication` (`proxies/upgrade.rs`) preserve each proxy's recorded format (`Binary` → `vibe-app-proxy`, `Script` → lossless managed proxy script with `vibe-managed-launcher: 1` header + recorded SHA-256) so subsequent `vibe app use`, `expose`, `hide`, `update -g`, `rollback`, or index protocol upgrades NEVER clobber a converted script proxy or falsely trigger `ForeignProxy`.
   - On Windows, handle filename extension swap cleanly (`<cmd>.exe` ↔ `<cmd>.cmd`): pre-check BOTH source ownership (`Recorded`/`Recognised`) AND destination (`Absent | Recorded`) before mutating either file!
2. **Bidirectional `convert` (`runners/convert.rs`):**
   - Targets:
     - `ConvertTarget::Package(String)` — converts all managed app wrappers (`runners.toml`), exported OS launchers (`runners.toml`/`exported.json`), and `opt/bin` proxies belonging to that package.
     - `ConvertTarget::All` — converts all managed launchers across the home.
     - `ConvertTarget::Path(PathBuf)` — converts a standalone `exe-runner` binary ↔ managed vibe script on disk!
   - Safety:
     - Computes live SHA-256 before any mutation.
     - Refuses to overwrite a foreign or user-modified script/binary (`ForeignLauncher` / `ModifiedLauncher`) unless `force == true` (and even with `force`, refuses if a `--path` script has no valid `vibe-managed-launcher: 1` spec to reconstruct from!).
     - Supports `dry_run: bool` returning a structured plan (`Vec<ConvertAction>`) with zero filesystem writes.
     - Atomic writes via `write_executable_atomic` + updated SHA-256 receipts.
3. **`inspect_path` & `create_standalone` (`runners/mod.rs`):**
   - `inspect_path(path: &Path) -> Result<InspectedLauncher, AppError>`: works on BOTH `exe-runner` binaries AND managed vibe scripts, returning format, target, args, env, unset, path_prepend, cwd, gui, icon presence, Mach-O ad-hoc signature status, and file SHA-256.
   - `create_standalone(spec: &RunnerSpec, out: &Path, mode: LauncherMode, explicit_icon: Option<&Path>) -> Result<CreatedLauncher, AppError>`: runs the 3-step icon cascade and emits `exe-runner` or managed script atomically.
4. **`gated_pub_doctest` compliance:** Every new `pub struct`, `pub enum`, and `pub fn` in `vibe-app` MUST have a compiled rustdoc example.

## Red-at-Baseline Acceptance Checks
- `bash tools/cargo-test-ran.sh -p vibe-app --lib runners::convert`
- `bash tools/cargo-test-ran.sh -p vibe-app --lib proxies::script_proxy`
  - Required tests:
    - `standalone_binary_to_script_to_binary_round_trip_is_lossless`
    - `modified_script_is_refused_without_force_and_preserved_on_disk`
    - `foreign_script_without_vibe_header_is_always_refused`
    - `proxy_convert_to_script_survives_subsequent_sync_captured_and_protocol_upgrade`
    - `windows_proxy_extension_swap_checks_destination_before_writing`
    - `dry_run_convert_plans_actions_with_zero_writes`

## Regression / Structural Gates
- `cargo test -p vibe-app --lib` & `cargo test -p vibe-app --doc`
- `cargo check -p vibe-cli`
- Every modified/added `src/*.rs` file ≤ 600 lines; ZERO `.unwrap()`/`.expect()` in `src/`.
