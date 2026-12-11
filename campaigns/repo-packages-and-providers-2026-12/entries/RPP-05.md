# Entry `RPP-05` — CLI Wiring (`vibe pkg pack`, `spot export-package`, `.vibepkg`, `repo` & External Provider Routing)

- **Wave:** 3a *(after `RPP-02`, `RPP-03`, `RPP-04` merged on `main`)*
- **Builder:** `vibevm-builder-6` (`claude-fable-5-2[1m]`), branch `rpp/RPP-05`
- **Spec Anchors:** `PROP-097#VIBEPKG-PORTABLE-ARCHIVE`, `PROP-097#REPO-PROVIDER-PACKAGES`, `PROP-097#PROVIDER-APP-LIFECYCLE-AND-SEARCH`

## Owned Write Area
- `crates/vibe-cli/src/**` (strictly keeping every touched `.rs` file `< 600` physical lines by placing new logic in focused submodules `commands/pkg_pack.rs`, `commands/repo_packages.rs`, `commands/provider_packages.rs`, `commands/search/provider.rs`, etc.)
- `crates/vibe-cli/tests/cli_repo_packages_and_vibepkg.rs`
- `crates/vibe-cli/tests/cli_external_package_providers.rs`

## Exact Deliverables
1. **Archive Packing & Spot Repo Export Commands:**
   - `vibe pkg pack <DIR> [--output <FILE>] [--force]` calling `vibe_registry::vibepkg::pack_vibepkg`.
   - `vibe registry spot export-package <REPO> --group <G> --name <N> [--version <V>] [--description <D>] [--output <FILE>] [--force]` (also reachable via `vibe tg spot export-package`) calling `vibe_registry::repo_packages::export_spot_repo_package`.
2. **Local `.vibepkg` & Telegram Share Dispatch + `kind = "repo"` Global Lifecycle:**
   - In `global_mcp_dispatch.rs` (and `tg_share_install.rs`), route local archive operands (`.vibepkg`, `.tar.gz`, `.zip`, or existing file path) and Telegram message links by verified `PackageKind`:
     - `-g` + `Repo` → `enroll_repo_package` (with `--yes` / attended consent);
     - `-g` + `App` → `vibe_app::install` + `sync_installed_provider_registries` if `[[package_provider]]` is declared;
     - `-g` + `Remap` → existing remap flow;
     - Registry-resolved `vibe install -g <group>/<name>` when target manifest is `kind = "repo"` → `enroll_repo_package`;
     - `vibe uninstall -g <target>` → checks installed `repo` receipts (`uninstall_repo_package`, supporting `--keep-repo`), provider-app dependent guards + `unregister_provider_registries`, and provider-installed app pre-uninstall RPC hook!
3. **Provider Resolution, App Run, List, Outdated, Update & Search:**
   - Support `<provider>:<query>[@<req>]` (`vibe install -g steam:snake`), `--registry <name_or_dir>` (accepting named registries/providers as well as directories), `<namespace_group>/<name>[@<req>]`, and bare `vibe install -g <name>[@<req>]` (checking native issued aliases + enabled `type = "provider"` rows in `registry.toml`; stderr attribution on unique hit, `exit 7` on multi-origin collision).
   - Wire `vibe search [--registry <name>] <query>` (`commands/search/provider.rs` + `(group, kind, name)` dedup in `search/support.rs`), optional `[launcher]` on `vibe app run <package> [launcher]`, `vibe app versions <package>`, `vibe outdated -g`, `vibe update -g <package>`, and `vibe list -g [--kind <kind>]` (including installed `repo` receipts and global `app`s without initializing a missing personal user project).
4. **End-to-End Subprocess CLI Test Suites:**
   - `cli_repo_packages_and_vibepkg.rs`: `.vibepkg` pack & install, Git + encrypted/plain Spot `repo` packages, `provided_by` round-trip, secret canary zero-leakage in `<settings>/cache` / `registry.toml` / outputs, `list -g --kind repo`, `uninstall -g` removing `registry.toml` rows & orphaned Spot keys.
   - `cli_external_package_providers.rs`: installs the real `campaigns/repo-packages-and-providers-2026-12/demo/mini-steam-pkg` (`org.arcade/mini-steam@1.0.0`) from a `.vibepkg`, verifies `type = "provider"` in `registry.toml`, runs `vibe search snake`, `vibe install -g snake` (and `steam:snake`), executes `snake --self-test` directly from `PATH` and `vibe app run -g snake -- --self-test`, checks `vibe app versions -g snake`, `vibe outdated -g`, upgrades `1.0.0 -> 1.1.0` via `vibe update -g snake`, verifies dependent refusal on `vibe uninstall -g org.arcade/mini-steam`, then cleanly uninstalls `snake` and `mini-steam`!
