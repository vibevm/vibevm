# Worker Packet — Wave 1 (`RPP-01`: Core `PackageKind::Repo`, Wire Codegen, Manifest Declarations, `RegistryType::Provider` & Locked Registry Writer)

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, `campaigns/repo-packages-and-providers-2026-12/CONTRACT.md` (§1), `campaigns/repo-packages-and-providers-2026-12/PLAN.md`, `campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-1-package-kinds-registries-and-spot.md` (§1–§2), `campaigns/repo-packages-and-providers-2026-12/audit/raw/gate-f-review.md` (§3), `vibevm/vibespecs/common/PROP-097-repo-packages-and-ecosystem-providers.xml`, and the target files you inspect/edit under the Authorized Write Area below.

## Worktree & Branch
- Worktree: `/data/orca/workspaces/vibevm/vibevm-builder-6`
- Branch: `rpp/RPP-01`

## Authorized Write Area
- `formats/vocabularies.json`, `schemas/**` (`extensions_report.jtd.json`, `doc_manifest.jtd.json`, `index_cli/e1/list_report.jtd.json`, `self_apply_report.jtd.json`), `crates/vibe-cli/resources/package-tree.schema.v{1,2}.json`
- `VIBEVM-SPEC.md`, `vibevm/vibespecs/common/PROP-000.xml`, `vibevm/vibespecs/boot/00-core.xml`, `crates/vibe-mcp/src/skill_template.md`
- `crates/vibe-wire/**` (regenerated via `cargo run --locked -p xtask -- codegen` + `behaviour/vocabularies.rs` + `tests/{vocabulary_parity.rs,open_vocabulary.rs}`)
- `crates/vibe-core/**`
- `crates/vibe-index/**`, `crates/vibe-doc/**`, `xtask/**`
- `RegistrySection` literal & `PackageKind`/`RegistryType` compile-closure sites in `crates/vibe-registry/src/{multi_registry_resolver/**,git_failure/**,index_client/**}`, `crates/vibe-package-source/src/source_progress_tests.rs` (test literal ONLY — never touch `fence_tests.rs` or `Cargo.toml`!), and `crates/vibe-cli/src/**`

## Critical Constraints
1. **Strict `< 600` physical lines on EVERY touched authored `.rs` file** (excluding `/generated/`):
   - Notice `document.rs` (582), `document/validation.rs` (585), `project.rs` (597), `global_registry.rs` (595), `cli/pkg.rs` (596), `commands/search.rs` (585), `commands/registry/publish.rs` (599) are already near 600 lines! Extract new logic (and existing helper functions if needed) into child modules (`manifest/package/repo_decl.rs`, `manifest/package/provider_decl.rs`, `manifest/document/validation/repo_and_provider.rs`, `global_registry/atomic_lock.rs`, etc.) FIRST so every touched authored `.rs` file stays `< 585` lines!
2. **Never hand-edit `crates/vibe-wire/src/generated/**`:** edit canonical `formats/` & `schemas/`, then run `TMPDIR=/tmp cargo run --locked -p xtask -- codegen` (making sure `~/.cargo/bin` or wherever `jtd-codegen` lives on `PATH` is preserved) and verify `TMPDIR=/tmp cargo run --locked -p xtask -- check-codegen`.
3. Attach `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#...");` on new modules.

## Exact Deliverables (Follow `CONTRACT.md` §1 Verbatim)
1. **`PackageKind::Repo` (`"repo"`) & Complete Parity Closure:**
   - Add `"repo"` after `"remap"` in `formats/vocabularies.json` and update all JTD/JSON schemas, `PackageKind::Repo` (`ALL: [PackageKind; 10]`, `pub const fn is_repo(self) -> bool`), `vibe-wire`, `vibe-index`, `vibe-doc`, `vibe-mcp/src/skill_template.md`, `vibe-cli` (`cli.rs`, `cli/init.rs`, `cli/pkg.rs`, `cli/pkg/discovery.rs`, `commands/extensions.rs`, `commands/init/{kinds.rs,prompts.rs}`), `xtask`, `VIBEVM-SPEC.md` (§4.1 `#### \`repo\`` heading + 3 inline lists), `PROP-000.xml`, `boot/00-core.xml` (`"only ten installable kinds"`), and `vocabulary_parity.rs` (`"only ten installable kinds"`).
   - Ensure `vibe init --kind repo` scaffolds a valid non-executable `kind = "repo"` `vibe.toml` (with a commented/placeholder `[[repository]]` or valid localdir/git example that passes `Manifest::parse_str`).
2. **Top-Level `[[repository]]` (`RepoEntryDecl`) & `[[package_provider]]` (`PackageProviderDecl`):**
   - Implement exact types, wire conversions (`ManifestWire` ↔ `Manifest`), and validation rules from `CONTRACT.md` §1.2:
     - Positive allowlist on `kind = "repo"`: `>= 1` `[[repository]]`, and EVERY other top-level manifest section (`project`, `workspace`, `requires`, `requires_any`, `recommends`, `suggests`, `features`, `boot_snippet`, `skill`, `mcp_server`, `binary`, `extension`, `mechanism`, `application`, `installer_options`, `package_provider`, `remap`, `documents`, `compile`, `processes`, `bootstrap`, `registry`, `mirror`, `override`, `policy`, `source_policy`) MUST be empty/`None`! Reject `[[repository]]` on non-`Repo` manifests and reject `RegistryType::Provider` inside `[[repository]]`.
     - `[[package_provider]]`: allowed only on `kind = "app"` with `[application]`; validate LDH `id` disjoint from `PackageKind` names and `["default","vibespecs","http","https","file","git","spot","tg"]`; validate `namespace_group` (`org.vibevm` / `org.vibevm.*` forbidden unless `package.group` itself is `org.vibevm` / `org.vibevm.*`); validate `protocol == "vibe-pkg-provider/1"`; for `ProviderTransportDecl::Cli { launcher }`, require every `[[installer_options]]` entry to declare a non-GUI launcher with `id == launcher`.
3. **`RegistrySection.provided_by`, `RegistryType::Provider`, and `mutate_registry_file_locked`:**
   - Implement `provided_by: Option<String>` (validated `<group>/<name>@<semver>`), `provider: Option<ProviderRegistryConfig>`, and `RegistryType::Provider` (`"provider"`, `RegistryType::is_git()` returning `false` for `Localdir | Spot | Provider`) per `CONTRACT.md` §1.3, updating `Raw` in `manifest/project/spot.rs` (or extracted sibling) so `toml_preserve` round-trips all registry types and `provided_by` cleanly without fake URLs.
   - Update all `RegistrySection` struct literals and `RegistryType` dispatch sites across the workspace (`multi_registry_resolver/catalog.rs` skipping `Provider` cleanly without Git clone, `git_failure/roster.rs`, `registry/config`, `workspace_tui/repos` rendering a safe Provider badge/card without spawning processes, `vvm/site`, `commands/search.rs` temporary `RegistryType::Provider` `continue` placeholder for `RPP-05`).
   - Implement `vibe_core::global_registry::mutate_registry_file_locked` (`CONTRACT.md` §1.3) using an OS file lock on `<reg_path>.lock` + `toml_preserve::render_preserving` + sibling temp file + atomic rename.
   - Add thorough unit tests in `vibe-core` covering `kind = "repo"` positive allowlist rejections, `[[package_provider]]` validation (including reserved `http`/`grpc` transport parsing & `org.vibevm.*` namespace protection), `RegistryType::Provider` + `provided_by` `toml_preserve` round-trip, and `mutate_registry_file_locked` concurrency/atomicity.

## Mandatory Gates Before `worker_done`
1. `TMPDIR=/tmp cargo run --locked -p xtask -- check-codegen`
2. `TMPDIR=/tmp cargo test --locked -p vibe-wire --test vocabulary_parity --test open_vocabulary`
3. `TMPDIR=/tmp cargo test --locked -p vibe-core`
4. `TMPDIR=/tmp cargo test --locked -p vibe-package-source` (verifying `fence_tests` remain 100% green)
5. `TMPDIR=/tmp cargo check --locked --workspace --all-targets`
6. Check `wc -l` on every touched authored `.rs` file (`< 600` physical lines) and `rustfmt --check --edition 2024` on all touched authored `.rs` files.
7. `TMPDIR=/tmp cargo run --locked -p xtask -- fs-guard check` (0 stale, 0 violations) and `TMPDIR=/tmp cargo run --locked -p xtask -- conform check` (0 new).
8. Commit cleanly on `rpp/RPP-01` (`feat(core): add repo package kind, provider declarations, and registry provenance`), ZERO AI attribution, NO `git push`, and call `orca orchestration worker_done`.
