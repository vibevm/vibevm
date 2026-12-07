# Entry EXR-03 — `crates/vibe-core` Manifest Fields (`env`, `system_launcher`, `StepKind::Wrapper`) & `[launchers]` Config

**Wave:** W2 | **Crate:** `crates/vibe-core` (+ minimal green-build shim in 4 `vibe-app` exhaustive matches) | **Depends On:** None (parallelizable with `EXR-04`)

## Goal
Extend `vibe.toml` application manifests and `UserConfig` / `SiteProfile` with optional, 100% `1.0.15`-compatible declarations for per-launcher `env`, `system_launcher`, declarative `kind = "wrapper"` install steps, and user/site `[launchers]` defaults (`mode`, `system`), keeping the entire workspace compiling green at end of Wave 2.

## Allowed Files
- `crates/vibe-core/src/manifest/mod.rs` (re-export `WrapperStepDecl`)
- `crates/vibe-core/src/manifest/package/application.rs`
- `crates/vibe-core/src/manifest/package/application/launcher_validation.rs`
- `crates/vibe-core/src/manifest/package/application/steps.rs` (add `StepKind::Wrapper`, handle in `StepKind::name()` and `StepKind::writes_out()`)
- `crates/vibe-core/src/manifest/package/application/step_validation.rs`
- `crates/vibe-core/src/manifest/package/application/wrapper.rs` (new submodule to keep existing files ≤600 lines)
- `crates/vibe-core/src/user_config.rs`
- `crates/vibe-core/src/user_config/launchers.rs` (new submodule)
- `crates/vibe-core/src/site_profile.rs` (+ optional submodule split `crates/vibe-core/src/site_profile/launchers.rs` or extracting a helper so `site_profile.rs` stays well below 600 lines; wire `launchers: self.launchers.clone()` in `SiteProfile::user_config_layer()`)
- Minimal Wave-2 green-build shims in `crates/vibe-app` (completed in `EXR-05`):
  - `crates/vibe-app/src/describe.rs` (add `StepKind::Wrapper` arm)
  - `crates/vibe-app/src/steps/kinds.rs` (add placeholder `StepKind::Wrapper` arm returning unsupported/unimplemented error until `EXR-05`)
  - `crates/vibe-app/src/index/launcher_wire.rs` (initialize `env: Default::default(), system_launcher: None` in `LauncherDecl` literal)
  - `crates/vibe-app/src/derive.rs` (initialize `env: Default::default(), system_launcher: None` in `LauncherDecl` literal)

## Required Behaviour
1. **Manifest (`vibe.toml`) — strictly optional, `skip_serializing_if` preserves `1.0.15` round-trip:**
   - `ApplicationDecl`: add `#[serde(default, skip_serializing_if = "Option::is_none")] pub system_launcher: Option<bool>`.
   - `LauncherDecl`: add:
     - `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub env: BTreeMap<String, String>`
     - `#[serde(default, skip_serializing_if = "Option::is_none")] pub system_launcher: Option<bool>`
   - `StepKind`: add variant `Wrapper(WrapperStepDecl)` (`#[serde(rename = "wrapper")]` — note `StepKind` uses `#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]` flattened in `StepDecl`; verify serde round-trip with `deny_unknown_fields` and use struct variant fields if serde flatten requires inline fields!):
     - `pub output: String` (relative path under `$VIBE_OUT`, no `..`, no leading `/`, no drive prefix)
     - `pub target: String` (non-empty; validates `$app_root`, `$app_bin`, `$vibe_home`, `$exe_dir`, or `command:NAME`)
     - `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub args: Vec<String>`
     - `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub env: BTreeMap<String, String>`
     - `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub env_unset: Vec<String>`
     - `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub path_prepend: Vec<String>`
     - `#[serde(default, skip_serializing_if = "Option::is_none")] pub working_directory: Option<String>`
     - `#[serde(default, skip_serializing_if = "std::ops::Not::not")] pub gui: bool`
     - `#[serde(default, skip_serializing_if = "Option::is_none")] pub icon: Option<String>`
   - `StepKind::name()` returns `"wrapper"`; `StepKind::writes_out()` returns `true`.
   - **Phase rule (pre-decided):** `StepKind::Wrapper` is allowed in **`StepPhase::Prepare` ONLY** (writes into `$VIBE_OUT` before placement; refused in `StepPhase::Finish` where no `$VIBE_OUT` exists).
   - Validation: `LauncherDecl.env` keys must be non-empty valid env names (no `=`, no NUL); values validated against allowed launcher placeholders (`$app_root`, `$app_bin`, `$project_root`, `$vibe_home`). `StepKind::Wrapper` validates `output`, `target`, `env`, `env_unset`, `path_prepend`, `working_directory`, `icon`.
2. **UserConfig & SiteProfile (`user_config/launchers.rs`):**
   - `LauncherModeConfig::{Binary, Script}` (`#[serde(rename_all = "kebab-case")]`) and `LaunchersConfig { mode: Option<LauncherModeConfig>, system: Option<bool> }` with `#[serde(deny_unknown_fields)]`.
   - Add `#[serde(default)] pub launchers: LaunchersConfig` to `UserConfig` and `SiteProfile` (and forward in `SiteProfile::user_config_layer()` + `UserConfig::over_site()`).
   - Helpers `LaunchersConfig::effective_mode(&self) -> LauncherModeConfig` (default `Binary`) and `effective_system(&self, cli_override: Option<bool>, launcher_decl: Option<bool>, app_decl: Option<bool>) -> bool` implementing `CLI > user/site config > launcher decl > app decl > false`.
3. **`gated_pub_doctest` compliance:** `vibe-core` is in `conform.toml` `gated_pub_doctest` — EVERY new `pub struct`, `pub enum`, and `pub fn` MUST have a compiled rustdoc example (`/// ``` ... ``` `).

## Red-at-Baseline Acceptance Checks
- `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::package::application::wrapper`
- `bash tools/cargo-test-ran.sh -p vibe-core --lib user_config::launchers`
  - Required tests:
    - `wrapper_step_parses_validates_and_rejects_traversal_output`
    - `wrapper_step_is_refused_in_finish_phase`
    - `launcher_env_and_system_launcher_round_trip_and_omit_when_absent`
    - `launchers_config_over_site_and_precedence_ladder_work`

## Regression / Structural Gates
- `cargo test -p vibe-core --doc`
- `cargo check -p vibe-app` (workspace green at end of Wave 2!)
- Every modified/added `src/*.rs` file ≤ 600 lines; ZERO `.unwrap()`/`.expect()` in `src/`.
