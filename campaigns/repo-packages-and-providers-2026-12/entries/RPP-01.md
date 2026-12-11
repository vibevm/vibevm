# Entry `RPP-01` — Core `PackageKind::Repo`, Wire Codegen, Manifest Declarations & `RegistryType::Provider`

- **Wave:** 1
- **Builder:** `vibevm-builder-6` (`claude-fable-5-2[1m]`), branch `rpp/RPP-01`
- **Spec Anchors:** `PROP-097#REPO-PROVIDER-PACKAGES`, `PROP-097#REGISTRY-PROVIDED-BY-PROVENANCE`, `PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL`

## Scope & Exact Deliverables
1. **Vocabulary & Wire Parity (`PackageKind::Repo`):**
   - Add `"repo"` after `"remap"` in `formats/vocabularies.json`.
   - Update `schemas/extensions_report.jtd.json`, `schemas/doc_manifest.jtd.json`, `schemas/self_apply_report.jtd.json` (adding `"provider"` to registry type enum if closed), `crates/vibe-cli/resources/package-tree.schema.v1.json`, and `package-tree.schema.v2.json`.
   - Run `TMPDIR=/tmp cargo run --locked -p xtask -- codegen` (never hand-edit `crates/vibe-wire/src/generated/**`).
   - Add `PackageKind::Repo` (`ALL: [PackageKind; 10]`, `is_repo()`) in `crates/vibe-core/src/package_ref/kind.rs`, update `crates/vibe-wire/src/behaviour/vocabularies.rs`, `crates/vibe-index/src/scanner/manifest.rs`, `crates/vibe-doc/src/{manifest/card.rs,media/placeholder.rs}`, `crates/vibe-cli/src/commands/extensions.rs`, `crates/vibe-cli/src/commands/init/{kinds.rs,prompts.rs}`, and all prose/test sites checked by `crates/vibe-wire/tests/{vocabulary_parity.rs,open_vocabulary.rs}` (`VIBEVM-SPEC.md`, `PROP-000.xml`, `vibevm/vibespecs/boot/00-core.xml`, `crates/vibe-core/src/error.rs`, CLI `--kind` help strings, `xtask`).
2. **Manifest Declarations & Validation (`crates/vibe-core/src/manifest/`):**
   - Extract new dedicated submodules (`crates/vibe-core/src/manifest/package/repo_decl.rs` and `provider_decl.rs`, plus `document/validation/repo_and_provider.rs`) so `document.rs` (582), `document/validation.rs` (585), and `project.rs` (597) stay strictly `< 600` lines (extracting existing helpers if needed to reduce them below 580!).
   - Implement `[[repository]]` (`Vec<RepoEntryDecl>`) on `[package]` with strict `kind == Repo` data-only validation (≥ 1 entry; forbid all executable/content/remap/dependency tables on `Repo`; forbid `[[repository]]` on non-`Repo` kinds).
   - Implement `[[package_provider]]` (`Vec<PackageProviderDecl>` with tagged `ProviderTransportDecl::{Cli { launcher }, Http { url }, Grpc { endpoint }}`) allowed only on `kind == App` with `[application]`, enforcing LDH `id` disjoint from `PackageKind` names & URL schemes, `namespace_group` disjoint from `org.vibevm.*` for third-party groups, `protocol == "vibe-pkg-provider/1"`, and valid `launcher` reference for `Cli`.
3. **`RegistrySection.provided_by` & `RegistryType::Provider`:**
   - Add `provided_by: Option<String>` (validated `<group>/<name>@<semver>`) and `provider: Option<ProviderRegistryConfig>` (`RegistryType::Provider`, `"provider"`) to `RegistrySection` and `crates/vibe-core/src/manifest/project/spot.rs` (`Raw`), splitting `project.rs` if needed to stay `< 600` lines.
   - Update exhaustive `RegistryType` match sites in `vibe-core`, `vibe-cli` (`registry/config`, `workspace_tui/repos`, `vvm/site`, `registry/publish`, `registry/mirror`, `tg_spot/copy`), and `vibe-registry` (`multi_registry_resolver`, `git_failure/roster.rs`) so `Provider` rows round-trip via `toml_preserve`, render cleanly, and never fall through to `git clone`.

## Mandatory Gates
- `cargo xtask check-codegen`
- `cargo test --locked -p vibe-wire --test vocabulary_parity --test open_vocabulary`
- `cargo test --locked -p vibe-core`
- `cargo check --locked --workspace --all-targets`
- Every touched `.rs` file `< 600` lines, `fs-guard check` (0 stale), `conform check` (0 new).
