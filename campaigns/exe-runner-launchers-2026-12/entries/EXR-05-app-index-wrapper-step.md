# Entry EXR-05 — `crates/vibe-app` Index `/9` Ladder, `LauncherDecl.env` Execution & `StepKind::Wrapper`

**Wave:** W3 | **Crate:** `crates/vibe-app` | **Depends On:** `EXR-02`, `EXR-03`, `EXR-04`

## Goal
Wire `vibe-user-applications/9` (strict lowest-protocol writer!), `LauncherDecl.env` runtime application, `StepKind::Wrapper` execution (emitting `$exe_dir`-relative `exe-runner` by default or managed script under `LauncherMode::Script`), and `applications/runners.toml` receipt tracking into `crates/vibe-app`.

## Allowed Files
- `crates/vibe-app/Cargo.toml` (add `vibe-exe-runner-kit.workspace = true`)
- `crates/vibe-app/src/lib.rs` (declare `pub mod runners;` and re-exports)
- `crates/vibe-app/src/settings.rs` (add `runners_path()` for `applications/runners.toml`)
- `crates/vibe-app/src/error.rs` (minimal delegation variant `Runner(#[from] RunnerError)` — keep ≤600 lines!)
- `crates/vibe-app/src/error_runners.rs` (new submodule: `pub enum RunnerError`, matching `error_catalog.rs`/`error_paths.rs`)
- `crates/vibe-app/src/codes.rs` (map `AppError::Runner(_)` in exhaustive error-code macro)
- `crates/vibe-app/src/index.rs`
- `crates/vibe-app/src/index/wire.rs`
- `crates/vibe-app/src/index/launcher_wire.rs`
- `crates/vibe-app/src/index/protocol.rs`
- `crates/vibe-app/src/index/upgrade_eight.rs` (new typed `e7 -> e8` promotion module mirroring `upgrade_seven.rs`)
- `crates/vibe-app/src/operations/pending/identity.rs` (update `e7::index::Installation` reference to `e8::index::Installation`)
- `crates/vibe-app/src/operations/apply.rs` (populate `Installation.system_launcher` and commit staged `runners.toml` receipts under lock ONLY after placement succeeds!)
- `crates/vibe-app/src/operations/mod.rs` (plumb `launcher_mode: LauncherMode` via additive default/builder so `vibe-cli` callers stay compiling green!)
- `crates/vibe-app/src/launch.rs` (and/or `crates/vibe-app/src/launch/resolve.rs`)
- `crates/vibe-app/src/steps/kinds.rs` (delegate `StepKind::Wrapper` arm cleanly to `installer/wrapper.rs` — keep ≤600 lines!)
- `crates/vibe-app/src/steps/plan.rs`
- `crates/vibe-app/src/steps/run.rs` (keep ≤600 lines! If needed, move a small helper into `installer/wrapper.rs` or sibling submodule so `run.rs` stays ≤595 lines)
- `crates/vibe-app/src/installer/mod.rs`
- `crates/vibe-app/src/installer/wrapper.rs` (new submodule)
- `crates/vibe-app/src/runners/mod.rs` + `crates/vibe-app/src/runners/receipts.rs` (new submodule for `applications/runners.toml` schema 1)
- Test fixture updates where `Installation { ... }` literals gain `system_launcher: None` (in `crates/vibe-app/src/{activation/tests,ecosystem/tests,icons/copies,index/tests,migrate/tests,paths/tests,portable/full_export/tests,portable/tests,storage/relocate,versions/tests,catalog}.rs` and `crates/vibe-app/tests/{detached_start,user_layer}.rs`)

## Required Behaviour
1. **Index protocol `/9` with strict lowest-protocol preservation (`index/*`):**
   - `Index::parse_with_protocol` accepts `vibe-user-applications/9` (`e8::index`) in addition to `/3..=8` (promoting `/8` → `/9` via `upgrade_eight.rs`).
   - `Index::minimum_reader()` returns `9` **ONLY** when at least one installation sets `system_launcher == Some(true)` or at least one launcher has non-empty `env` or `system_launcher == Some(true)`; otherwise emits `/3..=8` identically to `1.0.15`!
   - `protocol::carries` verifies `/9` facts are never silently dropped when writing `<9`.
   - `Installation` carries `pub system_launcher: Option<bool>`.
2. **Launcher `env` execution (`launch/*`):**
   - When `vibe app start` / `vibe app run` prepares a `Command`, expand `$app_root`, `$app_bin`, `$project_root`, `$vibe_home` in each `launcher.env` value and apply `.env(k, expanded_v)` to the spawned command.
3. **`StepKind::Wrapper` execution (`installer/wrapper.rs`, `steps/*`, `operations/apply.rs`):**
   - Receives active `LauncherMode` (`Binary` default | `Script`, plumbed via additive default on `InstallRequest` / `OperationContext`).
   - Stages wrapper file under `$VIBE_OUT` (`output`, appending `.exe` on Windows for `Binary` mode or `.cmd` on Windows for `Script` mode if no extension is already present).
   - Computes `$exe_dir`-relative paths wherever `target`, `working_directory`, `env` values, or `path_prepend` point inside `$VIBE_OUT` so the generated wrapper survives staging → library move → `vibe storage move` with ZERO rewrites!
   - Runs the owner's 3-step icon cascade via `vibe_exe_runner_kit::emit::resolve_icon`: explicit step/launcher/app icon → pure-Rust clone from target executable → keep stub default.
   - Emits patched `exe-runner` binary in `Binary` mode OR lossless managed script in `Script` mode.
   - Returns relative wrapper records (`path_rel`, `mode`, `sha256`, `spec`) to `operations/apply.rs`, which commits them into `applications/runners.toml` under lock ONLY after placement succeeds!
4. **`gated_pub_doctest` compliance:** `vibe-app` is in `conform.toml` `gated_pub_doctest` — EVERY new `pub struct`, `pub enum`, and `pub fn` MUST have a compiled rustdoc example (`/// ``` ... ``` `).

## Red-at-Baseline Acceptance Checks
- `bash tools/cargo-test-ran.sh -p vibe-app --lib installer::wrapper`
- `bash tools/cargo-test-ran.sh -p vibe-app --lib index::protocol::tests::index_upgrades_to_protocol_9`
  - Required tests:
    - `index_keeps_protocol_8_or_lower_when_no_launcher_env_or_system_launcher_is_set`
    - `index_upgrades_to_protocol_9_and_round_trips_launcher_env_and_system_launcher`
    - `wrapper_step_emits_relocatable_exe_runner_by_default_and_script_when_selected`
    - `wrapper_step_records_sha256_receipt_in_runners_toml`

## Regression / Structural Gates
- `cargo test -p vibe-app --lib` & `cargo test -p vibe-app --doc`
- `cargo check -p vibe-cli` (workspace compiles green!)
- Every modified/added `src/*.rs` file ≤ 600 lines; ZERO `.unwrap()`/`.expect()` in `src/`.
