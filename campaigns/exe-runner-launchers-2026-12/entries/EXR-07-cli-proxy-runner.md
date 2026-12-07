# Entry EXR-07 — `crates/vibe-cli` (`vibe-app-proxy` `/9`, `vibe app runner` CLI & Install/Export Flags)

**Wave:** W4 | **Crate:** `crates/vibe-cli` (+ `vibe-app` proxy-reader version test update) | **Depends On:** `EXR-06b`

## Goal
Complete the user-facing CLI and `vibe-app-proxy` surface:
1. Upgrade `vibe-app-proxy` to read `vibe-user-applications/9` and apply `launcher.env` (with `$app_root`/`$app_bin`/`$project_root`/`$vibe_home` expansion) before spawning.
2. Add `vibe app runner <convert|inspect|create>` subcommands.
3. Add `--launcher-mode <binary|script>` and `--system-launcher` / `--no-system-launcher` flags to `vibe install -g`, `vibe update -g`, and `vibe app launchers --export-system`, wired with exact precedence `CLI > config.toml > site-profile.toml > vibe.toml > default`.
4. Resolve platform system-launcher roots in `commands/app/facts.rs` (sanctioned `env_roots` file) and pass them into `vibe-app`.

## Allowed Files
- `crates/vibe-cli/Cargo.toml` (add `vibe-exe-runner-kit.workspace = true`)
- `crates/vibe-cli/src/bin/vibe-app-proxy.rs`
- `crates/vibe-cli/src/bin/vibe-app-proxy/index.rs`
- `crates/vibe-cli/src/bin/vibe-app-proxy/resolve.rs`
- `crates/vibe-cli/src/cli.rs` (declare `mod app_runner;` if sibling)
- `crates/vibe-cli/src/cli/app.rs` (keep ≤600 lines! Extract/flatten export launcher flags into `cli/app_runner.rs` so `cli/app.rs` stays ≤595 lines)
- `crates/vibe-cli/src/cli/app_runner.rs` (new submodule for `convert`, `inspect`, `create`, `LauncherModeArg`, and flattened `ExportLauncherFlags`)
- `crates/vibe-cli/src/cli/pkg.rs` (keep ≤600 lines! Flatten new flags via `cli/pkg/app_flags.rs`)
- `crates/vibe-cli/src/cli/pkg/app_flags.rs` (new submodule for `--launcher-mode`, `--system-launcher`, `--no-system-launcher`)
- `crates/vibe-cli/src/commands/app.rs` (dispatch `AppCommand::Runner`; keep ≤600 lines)
- `crates/vibe-cli/src/commands/app/runner.rs` (new submodule)
- `crates/vibe-cli/src/commands/app/facts.rs` (add system-wide roots helper: Linux `/usr/local/...`, macOS `/Applications` + `/usr/local/bin`, Windows `%ProgramData%\...`)
- `crates/vibe-cli/src/commands/app/export.rs` (wire `--system-launcher` / `--no-system-launcher` & `--launcher-mode`)
- `crates/vibe-cli/src/commands/app/global.rs` (currently 600 lines — extract a cohesive helper block into `commands/app/global/launchers.rs` so `global.rs` drops ≤560 lines!)
- `crates/vibe-cli/src/commands/app/global/launchers.rs` (new submodule for effective launcher mode/scope resolution + auto system-launcher export on `install -g` / `update -g`)
- `crates/vibe-cli/src/commands/app/lifecycle.rs` (if `UpdateArgs` wiring touches it)
- `crates/vibe-cli/tests/app_runner.rs` (new end-to-end CLI integration test)
- `crates/vibe-cli/tests/cli_app_proxy_index_versions.rs` (add `/9` protocol coverage)
- `crates/vibe-app/src/proxies/upgrade/tests.rs` (update expected max reader protocol `8` → `9` if pinned)

## Required Behaviour
1. **`vibe-app-proxy` `/9` support:**
   - `index.rs` accepts `"vibe-user-applications/9"` (`e8::index`) alongside `/3..=8`, copying `launcher.env` into `index::Launcher.env`.
   - `resolve.rs` expands `$app_root`, `$app_bin`, `$project_root` (mirroring existing `args`/`working_directory` template behavior), and `$vibe_home` in `launcher.env` values; `vibe-app-proxy.rs` applies `.env(k, v)` to the child `Command`.
   - Bump proxy `reader` capability in `vibe-app-proxy` from `8` → `9` cleanly and update `/9` tests in `cli_app_proxy_index_versions.rs` + `proxies/upgrade/tests.rs`.
2. **`vibe app runner` CLI (`cli/app_runner.rs`, `commands/app/runner.rs`):**
   - `vibe app runner convert [<PACKAGE> | --all | --path <FILE>] --to <binary|script> [--force] [--dry-run] [--json]`
   - `vibe app runner inspect <FILE> [--json]`
   - `vibe app runner create --target <PATH> --out <FILE> [--arg <ARG>...] [--env <K=V>...] [--unset-env <K>...] [--path-prepend <DIR>...] [--cwd <DIR>] [--icon <PATH>] [--gui] [--relative] [--format <binary|script>] [--json]`
3. **Install / Update / Export flags:**
   - `vibe install -g` & `vibe update -g`: accept `--launcher-mode <binary|script>`, `--system-launcher`, `--no-system-launcher` (mutually exclusive via `conflicts_with`). Does NOT trip the project-only flag guard in `global.rs`.
   - Auto-exports system-wide launcher on `install -g` / `update -g` whenever effective system scope resolves to `true` via `CLI > config.toml > site-profile.toml > launcher/app vibe.toml > false`!
   - `vibe app launchers --export-system`: accepts `--system-launcher` / `--no-system-launcher` and `--launcher-mode <binary|script>`.
4. **Hub-file line budgets:** Every modified `src/*.rs` file MUST stay strictly ≤ 600 lines (explicitly extract into `commands/app/global/launchers.rs`, `cli/pkg/app_flags.rs`, `cli/app_runner.rs`, `commands/app/runner.rs`).

## Red-at-Baseline Acceptance Checks
- `bash tools/cargo-test-ran.sh -p vibe-cli --test app_runner -- --nocapture`
  - Required end-to-end tests:
    - `cli_runner_create_execute_inspect_and_convert_round_trip`
    - `cli_install_flags_precedence_and_conflict_checks`
    - `vibe_app_proxy_reads_protocol_9_and_applies_launcher_env`

## Regression / Structural Gates
- `cargo test -p vibe-cli --bin vibe mcp_inventory_tests`
- `cargo test -p vibe-cli --test cli_app_proxy_index_versions`
- `cargo xtask specmap` & `cargo xtask conform check`
- Every modified/added `src/*.rs` file ≤ 600 lines; ZERO `.unwrap()`/`.expect()` in `src/`.
