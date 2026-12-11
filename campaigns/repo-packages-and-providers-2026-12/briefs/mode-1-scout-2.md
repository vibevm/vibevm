# Mode 1 Read-Only Audit Packet — Scout 2: `vibe-app` Lifecycle, External Provider Seam, Resolution & Search

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/VISION.md`, and perform scoped read-only source inspection (`Grep` / `Glob` / `Read`, plus `wc -l`) in `/data/orca/workspaces/vibevm/vibevm-builder-7` at pinned commit `f47aef82b`.

## Hard Rules
- **STRICTLY READ-ONLY** on all repository tracked files: do NOT edit source files, do NOT run `cargo build` or `cargo test`, do NOT run `git commit`.
- Write your complete line-cited Markdown report ONLY to:
  `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-2-app-lifecycle-and-provider-seam.md`

## Six Audit Questions (Cite exact `file:line` and report physical `wc -l` for every candidate file)

1. **`vibe-app` Manifest, Launchers, Scripts vs Binaries, and `Index` Storage:**
   - Inspect how `kind = "app"` manifests are parsed and validated in `vibe-core::manifest` and `crates/vibe-app/src/` (`resolve.rs`, `installer/*`, `operations/*`, `index/*`, `launch/*`, `paths/*`, `runners/*`, `proxies/*`).
   - How does `vibe-app` currently install and create PATH shims/runners for **scripts** (e.g., Python `.py` or shell scripts) vs native binaries across Linux/macOS/Windows (`RunnerSpec`, `LauncherMode::Script | Binary`, `vibe-app-proxy`, `SlotPaths`)?
   - What fields live in `vibe_app::Index` / `Installation` / `Method` (`index.rs`)? Does `Index` have `deny_unknown_fields` or JTD wire schema validation (`crates/vibe-wire/**`)?

2. **Declaring `[[package_provider]]` on an `app` & Registering `type = "provider"` in `registry.toml`:**
   - Trace what happens at the end of `vibe install -g <app>` (`crates/vibe-cli/src/commands/app/global.rs`, `global/launchers.rs`, `vibe_app::install`) and during `vibe uninstall -g <app>` (`global/removal.rs`, `crates/vibe-cli/src/commands/uninstall*`).
   - If an `app` manifest declares `[[package_provider]]` (e.g. `id = "steam"`, `namespace_group = "io.arcade.steam"`, `protocol = "vibe-pkg-provider/1"`, `transport = { kind = "cli", launcher = "mini-steam-provider" }` — plus reserved enum/config shape for future `http`/`grpc` daemons), how do we resolve the exact executable/launcher command path of the installed `app` slot and register/unregister its `[[registry]]` entry (`type = "provider"`, `provided_by = "<group>/<name>@<version>"`) in `registry.toml`?

3. **Name Resolution Seam (`vibe install -g steam:snake` and `vibe install -g snake`):**
   - Trace the exact call graph of `vibe install -g <arg>` from `crates/vibe-cli/src/commands/install/mod.rs` / `main.rs` → `commands/app/global.rs` → `commands/app/short_name.rs` → `commands/app/global/sources.rs` (`resolve_package_with_operation`, `resolve_package_newest`, `resolve_installed_update`).
   - Notice `InstallArgs` / `PackageRef` parsing: how does `vibe install -g mcp:...` or `https://t.me/...` intercept arguments before `PackageRef::parse`? (`steam:snake` would otherwise look like `<kind>:snake` where `PackageKind::from_str("steam")` fails unless intercepted or handled cleanly!).
   - How does bare-name qualification in `commands/app/short_name.rs` work today (`PROP-008 §2.6` issued aliases + installed home inventory)? How should `short_name.rs` and `global/sources.rs` walk `type = "provider"` entries from `registry.toml` so:
     - `vibe install -g steam:snake` (or `--registry steam snake` or `io.arcade.steam/snake`) queries provider `steam` directly;
     - `vibe install -g snake` checks native issued aliases AND active `type = "provider"` entries in `registry.toml`, attributes a unique match (`via provider steam`), and refuses collisions cleanly?

4. **Installing, Running, Listing, Checking Versions, Updating, and Uninstalling Provider-Managed Apps:**
   - Trace how `vibe_app::ResolvedPackage` is constructed (`ResolvedPackage::from_cached` or in-memory!) and passed to `vibe_app::install`!
   - **CRITICAL QUESTION:** Can an external provider's `resolve` + `install` response synthesize/drive a real `vibe-app` installation (`Installation` in `Index`, real slot under `libraries/<lib>/apps/io.arcade.steam/snake/1.0.0/`, real `SlotPaths` / `RunnerSpec` PATH shims so typing `snake` in bash executes the Python game directly, and `vibe app run snake` works!), OR does `vibe-app` have a custom step / `Method` variant? Compare:
     - Synthesizing a `ResolvedPackage` whose installer step delegates to the provider CLI (`--vibe-provider-rpc` `install` writing into the staged slot dir, then `vibe-app`'s own atomic slot commit + `sync_slot_paths` + `Index` record + `LauncherCatalog` runs unchanged!), vs a separate code path! (Think how much of `vibe list -g`, `vibe app run`, `vibe app versions`, `vibe outdated -g`, `vibe update -g`, `vibe uninstall -g` works AUTOMATICALLY if it goes through `vibe-app`'s real slot & `Index` machinery!)
   - Check `vibe app versions`, `vibe outdated -g`, `vibe update -g`, and `vibe uninstall -g` for provider-backed installations (`uninstall` invoking provider `uninstall` hook before removing the slot).

5. **`vibe search` Integration Across `registry.toml`:**
   - Trace `crates/vibe-cli/src/commands/search.rs` and `crates/vibe-cli/src/commands/search/{spot_local.rs,report.rs,human.rs}`!
   - Look at how `spot_local.rs` ALREADY hooks Spot repositories from `effective_registries` into `vibe search`! Can `type = "provider"` registries in `effective_registries` hook into `vibe search` (including `vibe search --registry steam <query>` and `--json` output) along the exact same seam? Check if `search` output is validated against any JTD schema in `crates/vibe-wire/`.

6. **Candidate File Physical Line Counts & Mode 3 Behavioral Witnesses:**
   - Table of every candidate `.rs` file with exact `wc -l` (flagging any file `>= 480` lines) + concrete Mode 3 test witnesses.

When finished writing `/data/git/vibevm/campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-2-app-lifecycle-and-provider-seam.md`, call `orca orchestration worker_done`.
