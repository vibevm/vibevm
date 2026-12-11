# Worker Packet — Wave 3a (`RPP-05`: CLI Wiring for `vibe pkg pack`, `spot export-package`, `.vibepkg`, `kind = "repo"` & External Package Providers)

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, `campaigns/repo-packages-and-providers-2026-12/CONTRACT.md` (§2, §3, §4), `campaigns/repo-packages-and-providers-2026-12/entries/RPP-05.md`, `campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-2-app-lifecycle-and-provider-seam.md` (§2–§5), `vibevm/vibespecs/common/PROP-097-repo-packages-and-ecosystem-providers.xml`, the public exports of `crates/vibe-registry/src/{vibepkg.rs,repo_packages.rs}`, `crates/vibe-app/src/provider.rs`, `campaigns/repo-packages-and-providers-2026-12/demo/mini-steam-pkg/package/vibe.toml`, and the `crates/vibe-cli/src/**` files you inspect/edit.

## Worktree & Branch
- Worktree: `/data/orca/workspaces/vibevm/vibevm-builder-6`
- Branch: `rpp/RPP-05` (checked out from `main` after `RPP-01..04` are merged).

## Authorized Write Area
- `crates/vibe-cli/src/**`
- `crates/vibe-cli/tests/cli_repo_packages_and_vibepkg.rs`
- `crates/vibe-cli/tests/cli_external_package_providers.rs`

## Critical Line-Cap Warning (`< 600` Physical Lines on EVERY Touched Authored `.rs` File!)
Several existing `vibe-cli` files sit right below 600 lines (`main.rs` ~594, `cli/app.rs` ~598, `cli/pkg.rs` ~596, `cli/registry.rs` ~582, `cli/tg.rs` ~578, `commands/app.rs` ~588, `commands/search.rs` ~585, `commands/outdated.rs` ~599, `commands/personal.rs` ~554, `commands/app/global.rs` ~543, `commands/app/short_name.rs` ~505).
**BEFORE adding any subcommand/flag/dispatch arm to a `>= 570`-line file, extract an existing cohesive block into a child module so EVERY touched `.rs` file ends strictly `< 585` lines (`wc -l`)!** Put all new command logic in new focused files:
- `crates/vibe-cli/src/cli/pkg_pack.rs` + `crates/vibe-cli/src/commands/pkg_pack.rs`
- `crates/vibe-cli/src/commands/repo_packages.rs`
- `crates/vibe-cli/src/commands/provider_packages.rs` (and submodules if > 450 lines)
- `crates/vibe-cli/src/commands/search/provider.rs`

## Exact Deliverables
1. **Archive Packing & Spot Repo Export Subcommands:**
   - `vibe pkg pack <DIR> [--output <FILE>] [--force]` (default `--output` = `<name>-<version>.vibepkg` in CWD): calls `vibe_registry::vibepkg::pack_vibepkg`, prints human summary (`package`, `kind`, `output`, `archive_sha256`, `tree_sha256`) or `--json` envelope.
   - `vibe registry spot export-package <REPO> --group <GROUP> --name <NAME> [--version <SEMVER>] [--description <TEXT>] [--output <FILE>] [--force]` (default `--version` = `1.0.0`, default `--output` = `<name>-<version>.vibepkg`; also reachable via `vibe tg spot export-package`): calls `vibe_registry::repo_packages::export_spot_repo_package` and emits safe summary/JSON (never echoing secret bytes).
2. **Direct `.vibepkg`/`.tar.gz`/`.zip` Archive Install + Telegram Share `kind = "repo"` Support:**
   - In `global_mcp_dispatch::run_install`, recognize a single local archive file operand (`*.vibepkg`, `*.tar.gz`, `*.zip`, or an existing regular file path) BEFORE `PackageRef::parse`:
     - Extract via `vibe_registry::vibepkg::extract_verified_archive` (refusing `--plan-only` mutations before writing anything!).
     - When `-g` (`args.global`):
       - `PackageKind::Repo` → `commands::repo_packages::install_from_stage` (`enroll_repo_package`, wiring live Spot transport + `JoinConsentPrompt` (`args.assume_yes`) when any `[[repository]]` is `Spot`, NEVER calling `into_store` so secrets never enter `<settings>/cache/`!).
       - `PackageKind::App` → `stage.into_store(&store_root)` → `vibe_app::ResolvedPackage::from_cached` → `app::global::install_with_selected`, AND on success call `vibe_app::provider::sync_installed_provider_registries` if `!manifest.package_provider.is_empty()`!
       - `PackageKind::Remap` → `stage.into_store` → existing global remap install!
       - Other kinds → actionable error recommending `vibe install <file>` without `-g`.
     - Without `-g`:
       - `PackageKind::Repo` → enroll into project-local `.vibe/registry.local.toml` for non-Spot Git/localdir repos (refuse encrypted Spot without `-g` naming `vibe install -g`).
       - Ordinary project kinds → `stage.into_store` + `args.message_pin` → `install::run_direct`.
   - Update `commands/tg_share_install.rs` to use `stage_from_fetched_message` and dispatch `PackageKind::Repo` to `enroll_repo_package` BEFORE `into_store` on `-g`!
   - Also support `vibe install -g <group>/<name>[@<req>]` when resolved from a configured registry (including an encrypted Spot registry!) and the fetched manifest has `kind == PackageKind::Repo` or `kind == PackageKind::App` with `[[package_provider]]` (ensure `app::global` calls `sync_installed_provider_registries` after ANY successful global `app` install/update, whether from registry, Spot, Telegram share, or `.vibepkg`!).
3. **Global Uninstall (`kind = "repo"`, Provider Apps, and Provider-Installed Apps):**
   - In `global_mcp_dispatch::run_uninstall` / `app/global/removal.rs`:
     - Add `--keep-repo` flag on `UninstallArgs`.
     - If target matches an installed `repo` receipt (`list_installed_repo_packages`), run `uninstall_repo_package(..., args.keep_repo)` and render summary/JSON!
     - When uninstalling a global `app`:
       - Check if it owns `type = "provider"` registries: if `active_dependents_of_provider` is non-empty and `!args.cascade`, refuse cleanly listing dependent apps! If `args.cascade`, uninstall dependent apps first (calling `notify_uninstall` + `vibe_app::uninstall` + `remove_provider_installation_record`), then uninstall the provider app and call `unregister_provider_registries`!
       - If the app being uninstalled is itself in `load_provider_installations`, call `BoundProviderClient::open` + `notify_uninstall` before `vibe_app::uninstall` (if `--force` is passed and provider is broken/disabled, warn and proceed with local cleanup), then `remove_provider_installation_record`!
4. **External Provider Name Resolution & Lifecycle (`steam:snake`, `--registry steam`, `io.arcade.steam/snake`, bare `snake`):**
   - **Security rule (`H5`):** Only load `RegistryType::Provider` rows from **user** (`~/.vibe/registry.toml`) and **site** layers (ignore/refuse any `type = "provider"` row in `.vibe/registry.local.toml` or project `vibe.toml`!).
   - **`<provider>:<query>[@<req>]`** (e.g. `vibe install -g steam:snake` or `steam:snake@=1.0.0`): intercept in `global_mcp_dispatch::run_install` when `-g` is set and prefix before `:` is neither `"mcp"`, a URL scheme, nor a `PackageKind`; route directly to user/site provider `id == prefix` → `BoundProviderClient::open` → `resolve` → `stage_resolved_package` → `vibe_app::install` → `record_provider_installation`!
   - **`--registry <selector>` on `InstallArgs` / `UpdateArgs` (`-g`):** accept either an existing directory path OR a configured registry/provider alias name (change CLI field or add fallback check when `path` is not an existing directory on disk and matches a configured registry `name`!).
   - **Qualified `<namespace_group>/<name>[@<req>]` & Bare `vibe install -g <name>[@<req>]`:**
     - If `<group>` matches an enabled user/site `type = "provider"` row's `namespace_group`, resolve & stage via that provider!
     - For bare `<name>[@<req>]` (not already installed in `Index`): gather native issued-alias candidates AND query `resolve` on all enabled user/site `type = "provider"` rows (if an enabled provider errors with anything other than `ProviderError::NotFound`, fail closed rather than claiming uniqueness!).
       - `1` total candidate from provider `P` → print `resolved <name> → <ns>/<canonical>@<ver> (via provider <P>)` to stderr, stage, `vibe_app::install`, and `record_provider_installation`!
       - `>= 2` candidates across native/providers → deterministic ambiguity refusal with exit code `7` (`InstallError::AmbiguousPackage`) listing `<provider>:<name>` and `<group>/<name>`!
   - **Companion Commands:**
     - `vibe search [--registry <name>] <query>`: dispatch `RegistryType::Provider` (user/site rows only; skip cleanly under `--offline` without spawning!) via `commands/search/provider.rs`, and update `commands/search/support.rs` dedup key to include `group` so distinct groups sharing `name` are both shown!
     - `vibe app run <package> [launcher]`: make `launcher` optional (`Option<String>`); when `None`, choose the installation's default launcher or sole launcher!
     - `vibe app versions [-g] <package>`, `vibe outdated -g` (add `-g`/`--global` to `OutdatedArgs`), and `vibe update -g [<package>...]`: query `BoundProviderClient::versions` / `resolve` + `stage_resolved_package` for installations recorded in `load_provider_installations`!
     - `vibe list -g [--kind <kind>] [--json]`: compose personal user-project packages (if initialized; do NOT fail or initialize if absent!) + `list_installed_repo_packages` (`kind = "repo"`) + global `vibe_app::list` (`kind = "app"`), filtered by `--kind`!
5. **Subprocess Integration Witnesses (`cli_repo_packages_and_vibepkg.rs` & `cli_external_package_providers.rs`):**
   - Exercise every single requirement in `entries/RPP-05.md` §4, including driving the real `campaigns/repo-packages-and-providers-2026-12/demo/mini-steam-pkg/package` (`org.arcade/mini-steam@1.0.0`) packed as a `.vibepkg`, installing `snake@=1.0.0` (or `steam:snake@=1.0.0`), running `snake --self-test` directly via its generated PATH shim AND via `vibe app run -g snake -- --self-test`, running `vibe search snake`, checking `vibe outdated -g`, upgrading `1.0.0 -> 1.1.0` via `vibe update -g snake` and asserting `snake --version` prints `1.1.0`, testing collision exit 7, `--offline` zero-spawn, dependent uninstall refusal, `--cascade` / ordered uninstall, and `kind = "repo"` `.vibepkg` secret non-retention + `uninstall -g` cleanup!

## Mandatory Gates Before `worker_done`
1. `rustfmt --check --edition 2024` on all touched/created authored `.rs` files, and `wc -l` strictly `< 600` on EVERY one of them!
2. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_repo_packages_and_vibepkg --test cli_external_package_providers --test cli_app_short_name --test cli_remap_packages`
3. `TMPDIR=/tmp cargo check --locked --workspace --all-targets` and `TMPDIR=/tmp cargo check --locked --target x86_64-pc-windows-gnu -p vibe-cli --bin vibe`
4. `TMPDIR=/tmp cargo run --locked -p xtask -- fs-guard check` (0 stale, 0 violations) and `TMPDIR=/tmp cargo run --locked -p xtask -- conform check` (0 new).
5. Commit cleanly on `rpp/RPP-05` (`feat(cli): wire vibepkg, repo packages, and external package ecosystem providers`), ZERO AI attribution, NO `git push`, and call `orca orchestration worker_done`.
