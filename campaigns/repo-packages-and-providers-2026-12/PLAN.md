# Mode 2 Execution Plan (Gate F Rev 2) — `repo-packages-and-providers-2026-12`

- **VibeSDD Change:** `chg-8f1569ab24a8d9fcd767e1118b99fb16`
- **Builder Pool:** Orca `vibevm-builder-6..9` (`--agent claude --model "claude-fable-5-2[1m]"`)

## Disjoint Wave DAG & Exact Path Manifest

| Wave | Entry | Worktree | Branch | Exact Authorized Write Area | Depends On |
| --- | --- | --- | --- | --- | --- |
| **Wave 1** | `RPP-01` | `vibevm-builder-6` | `rpp/RPP-01` | `formats/vocabularies.json`, `schemas/**`, `VIBEVM-SPEC.md`, `vibevm/vibespecs/common/PROP-000.xml`, `vibevm/vibespecs/boot/00-core.xml`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-wire/**`, `crates/vibe-core/**` (including `global_registry/atomic_lock.rs`), `crates/vibe-index/**`, `crates/vibe-doc/**`, `xtask/**`, plus `RegistrySection` literal & `PackageKind`/`RegistryType` compile-closure sites in `crates/vibe-registry/src/{multi_registry_resolver/**,git_failure/**,index_client/**}`, `crates/vibe-package-source/src/source_progress_tests.rs` (test literal only), and `crates/vibe-cli/{resources/**,src/**}` | Gate F Rev 2 baseline |
| **Wave 2a** *(parallel)* | `RPP-02` | `vibevm-builder-6` | `rpp/RPP-02` | `crates/vibe-registry/src/{vibepkg.rs,vibepkg/**,repo_packages.rs,repo_packages/**,lib.rs,spot/accounts/store.rs}` + `crates/vibe-registry/tests/repo_packages_and_vibepkg.rs` | `RPP-01` merged & green on `main` |
| **Wave 2b** *(parallel)* | `RPP-03` | `vibevm-builder-7` | `rpp/RPP-03` | `crates/vibe-app/src/{provider.rs,provider/**,lib.rs}` + `crates/vibe-app/tests/external_provider_engine.rs` (self-contained test provider fixtures; zero dependency on `RPP-04`) | `RPP-01` merged & green on `main` |
| **Wave 2c** *(parallel)* | `RPP-04` | `vibevm-builder-8` | `rpp/RPP-04` | `campaigns/repo-packages-and-providers-2026-12/demo/**` + `.gitignore` entry for `demo/dist/*.vibepkg` | `RPP-01` merged & green on `main` |
| **Wave 3a** | `RPP-05` | `vibevm-builder-6` | `rpp/RPP-05` | `crates/vibe-cli/src/**` + `crates/vibe-cli/tests/{cli_repo_packages_and_vibepkg.rs,cli_external_package_providers.rs}` | `RPP-02`, `RPP-03`, `RPP-04` merged on `main` |
| **Wave 3b** | Live Demo & Closeout | Host `main` | `main` | Live `@olegchir` encrypted Telegram Spot repo + `org.arcade/mini-steam` publish + gitignored `demo/dist/arcade-vault-repo-1.0.0.vibepkg` + clean-state 4-step E2E verification retained for owner inspection; `PROP-097` → `impl/done`, `specmap`, `fs-guard`, `conform`, Windows GNU, `vibe check`, `VERIFICATION-REPORT.md`, `vibe change close` | `RPP-05` merged & all offline suites green |
