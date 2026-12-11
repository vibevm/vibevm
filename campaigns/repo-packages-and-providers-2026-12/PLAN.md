# Mode 2 Execution Plan — `repo-packages-and-providers-2026-12`

- **VibeSDD Change:** `chg-8f1569ab24a8d9fcd767e1118b99fb16`
- **Builder Pool:** Orca `vibevm-builder-6..9` (`--agent claude --model "claude-fable-5-2[1m]"`)

## Disjoint Wave DAG

| Wave | Entry | Worktree | Branch | Owned Write Area | Depends On |
| --- | --- | --- | --- | --- | --- |
| **Wave 1** | `RPP-01` | `vibevm-builder-6` | `rpp/RPP-01` | `formats/vocabularies.json`, `schemas/**`, `VIBEVM-SPEC.md`, `PROP-000.xml`, `boot/00-core.xml`, `crates/vibe-wire/**`, `crates/vibe-core/**` (`PackageKind::Repo`, `[[repository]]`, `[[package_provider]]`, `RegistrySection.provided_by`, `RegistryType::Provider`), plus mechanical `PackageKind::Repo` / `RegistryType::Provider` match arms in `vibe-index`, `vibe-doc`, `xtask`, and `vibe-cli` help/TUI/site views | Gate F PASS |
| **Wave 2a** *(parallel)* | `RPP-02` | `vibevm-builder-6` | `rpp/RPP-02` | `crates/vibe-registry/src/{vibepkg.rs,repo_packages/**,lib.rs,multi_registry_resolver/**,git_failure/**}` + `crates/vibe-registry/tests/repo_packages_and_vibepkg.rs` | `RPP-01` merged on `main` |
| **Wave 2b** *(parallel)* | `RPP-03` | `vibevm-builder-7` | `rpp/RPP-03` | `crates/vibe-app/src/{provider/**,lib.rs}` + `crates/vibe-app/tests/external_provider_engine.rs` | `RPP-01` merged on `main` |
| **Wave 2c** *(parallel)* | `RPP-04` | `vibevm-builder-8` | `rpp/RPP-04` | `campaigns/repo-packages-and-providers-2026-12/demo/**` (playable Python `snake.py` + headless `--self-test`, Python `mini_steam_provider.py` + `org.arcade/mini-steam` `app` package bundling `snake@1.0.0` & `1.1.0`, Python test suite) | `RPP-01` merged on `main` |
| **Wave 3a** | `RPP-05` | `vibevm-builder-6` | `rpp/RPP-05` | `crates/vibe-cli/src/**` (`vibe pkg pack`, `spot export-package`, local `.vibepkg` & `t.me` `repo` install, provider auto-registration, `steam:snake` & bare `snake` routing, `vibe search` provider adapter, optional `app run` launcher, `list -g` & `outdated -g`) + `crates/vibe-cli/tests/{cli_repo_packages_and_vibepkg.rs,cli_external_package_providers.rs}` | `RPP-02`, `RPP-03`, `RPP-04` merged on `main` |
| **Wave 3b** | Live Demo & Closeout | Host `main` | `main` | Live `@olegchir` encrypted Telegram Spot repository creation, `org.arcade/mini-steam` publication, `.vibepkg` chat-file export, full 4-step clean-room E2E verification + retention for owner check, `PROP-097` → `impl/done`, `specmap`, `fs-guard`, `conform`, Windows GNU, `vibe check`, `VERIFICATION-REPORT.md`, `vibe change close` | `RPP-05` merged on `main` |
