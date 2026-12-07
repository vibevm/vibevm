# Entry `VWT-02` — Shared `vibe-core::storage` Pure DTOs & 3-Tier Linking Config (`vibe-core`, `vibe-app`)

- **Milestone:** M1 (Foundation) · **Wave:** 1 · **Depends on:** none (100% disjoint from `VWT-01`!)
- **Live `specmark` Anchor (Waves 1–5):** `spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries`
- **Owned Write Area (Verified Against `HEAD b63012295`):**
  - `crates/vibe-core/src/storage.rs` (new)
  - `crates/vibe-core/src/lib.rs` (expose `pub mod storage;`)
  - `crates/vibe-core/src/user_config/linking.rs` (new — keeps `user_config.rs` under 600 LOC, currently 577 LOC!)
  - `crates/vibe-core/src/user_config.rs` (wire `pub linking: LinkingConfig` and add `pub gitignore_deps: Option<bool>` to existing `InstallConfig`!)
  - `crates/vibe-core/src/site_profile.rs` (add optional `linking` section with `skip_serializing_if`)
  - `crates/vibe-core/src/manifest/linking.rs` (new — keeps `document.rs` under 600 LOC, currently 574 LOC!)
  - `crates/vibe-core/src/manifest/{mod.rs, document.rs, package/visibility.rs}` (wire optional `linking` + `install` into `Manifest` and `#[serde(deny_unknown_fields)]` `ManifestWire`!)
  - `crates/vibe-app/src/storage/mod.rs` (re-export `vibe_core::storage::*` with zero breaking API change!)

## Exact Scope & API Contract
1. **Pure-DTO Extraction to `vibe-core::storage` (Zero `chrono`/`SettingsRoot` in `vibe-core`!):**
   - Move ONLY pure data types + pure TOML config load/validate helpers from `crates/vibe-app/src/storage/mod.rs` into `crates/vibe-core/src/storage.rs`:
     - `StorageConfig`, `Library`, `LibraryMarker`, `DEFAULT_LIBRARY`, `INSTALL_ROOT_LIBRARY`, `LIBRARY_MARKER`
     - `Library::vibedeps_store_root(&self) -> PathBuf` returning `<library_path>/store/vibedeps`
     - Pure `StorageConfig::parse_toml(s: &str)` / `StorageConfig::load_from_path(path: &Path)` (no `chrono`, no `SettingsRoot`, no `StateError`, no `write_atomic`!).
   - Keep `Storage`, `Availability`, `create_library`, `usable`, etc. inside `crates/vibe-app/src/storage/mod.rs`, re-exporting `pub use vibe_core::storage::{StorageConfig, Library, LibraryMarker, DEFAULT_LIBRARY, INSTALL_ROOT_LIBRARY, LIBRARY_MARKER};` so every existing `vibe-app` and `vibe-cli` caller compiles unchanged!
2. **3-Tier Linking & Install Config (`1.0.15`-Compatible, Respecting `deny_unknown_fields`):**
   - `LinkingModeChoice`: `Auto | Reflink | Hardlink | Copy | Symlink` (`#[serde(rename_all = "kebab-case")]`, `Default = Auto`).
   - `LinkingConfig { pub mode: Option<LinkingModeChoice>, pub vibedeps_target: Option<PathBuf> }` (`#[serde(default, deny_unknown_fields)]`, `is_empty()` helper for `skip_serializing_if`).
   - `InstallPolicyConfig { pub gitignore_deps: Option<bool> }` on `Manifest` / `ManifestWire`, and `pub gitignore_deps: Option<bool>` on existing `user_config::InstallConfig` (do NOT create a duplicate `[install]` table in `UserConfig`!).
   - Resolution helper `resolve_linking_mode(cli, worktree_local, project, user_global) -> LinkingModeChoice` enforcing exact precedence `CLI > per-worktree > per-project > per-user-global` defaulting to `Auto`.
   - All new fields MUST have `#[serde(default, skip_serializing_if = "...")]` so existing `config.toml`, `site-profile.toml`, and `vibe.toml` round-trip byte-identically when unset (`1.0.15` compatibility!).
3. **Discipline:** Every new `pub` item in `vibe-core` and `vibe-app` carries a compiled rustdoc example (`gated_pub_doctest`); EVERY touched file ≤ 600 lines (specifically verify `user_config.rs` ≤ 600 and `manifest/document.rs` ≤ 600!); zero `.unwrap()`/`.expect()` in non-test `src/`.

## Verification (Fail-Before / Pass-After)
- `rustfmt --edition 2024 --check` on all touched files
- `bash tools/cargo-test-ran.sh -p vibe-core -p vibe-app` (including doctests & `storage.toml` round-trip + 3-tier precedence + backwards-compat `vibe.toml`/`config.toml` deserialization tests)
- `cargo xtask specmap && cargo xtask specmap --check && cargo xtask conform check` (0 new findings)
