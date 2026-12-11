# Worker Packet — Wave 2b (`RPP-03`: External Package Provider Protocol `vibe-pkg-provider/1` & `vibe-app` Synthesis Engine)

`##subagent-quiet-clause` — Do NOT run the full 145k session boot lane. Read ONLY this packet, `campaigns/repo-packages-and-providers-2026-12/CONTRACT.md` (§1.3, §3), `campaigns/repo-packages-and-providers-2026-12/entries/RPP-03.md`, `campaigns/repo-packages-and-providers-2026-12/audit/raw/scout-2-app-lifecycle-and-provider-seam.md` (§1, §2, §4), `vibevm/vibespecs/common/PROP-097-repo-packages-and-ecosystem-providers.xml`, and the existing files in `crates/vibe-app/src/` (`lib.rs`, `resolve.rs`, `index.rs`, `launch.rs`, `operations/install.rs`, `operations/remove.rs`, `settings.rs`, `storage.rs`) and `crates/vibe-core/src/{global_registry/**,manifest/package/{application.rs,provider_decl.rs}}`.

## Worktree & Branch
- Worktree: `/data/orca/workspaces/vibevm/vibevm-builder-7`
- Branch: `rpp/RPP-03` (checked out from `main` after `RPP-01` merge).

## Authorized Write Area (100% Disjoint From `RPP-02`!)
- `crates/vibe-app/src/provider.rs` and `crates/vibe-app/src/provider/**` (`protocol.rs`, `transport.rs`, `synthesize.rs`, `ledger.rs`, `registry_sync.rs`)
- `crates/vibe-app/src/lib.rs` (adding `pub mod provider;`)
- `crates/vibe-app/tests/external_provider_engine.rs`

## Critical Constraints
1. Every touched/created `.rs` file strictly `< 600` physical lines (`wc -l`).
2. Attach `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL");` (and `#PROVIDER-APP-LIFECYCLE-AND-SEARCH` on `synthesize.rs`/`ledger.rs`).
3. Implement the **EXACT** public types and method signatures frozen in `CONTRACT.md` §3 (`vibe_app::provider::*`), AND match the **EXACT** JSON RPC wire envelopes below so `RPP-04` (`mini_steam_provider.py`) and `RPP-05` (`vibe-cli`) interoperate on the first try!

## Authoritative `vibe-pkg-provider/1` JSON Wire Envelopes
- **Request on child `stdin` (one UTF-8 JSON object + `\n`):**
  - `{"protocol":"vibe-pkg-provider/1","op":"info"}`
  - `{"protocol":"vibe-pkg-provider/1","op":"search","query":"snake","limit":20}`
  - `{"protocol":"vibe-pkg-provider/1","op":"versions","query":"snake"}`
  - `{"protocol":"vibe-pkg-provider/1","op":"resolve","query":"snake","version_req":"*","platform":"linux","arch":"x86_64"}` (`version_req` string or `null`)
  - `{"protocol":"vibe-pkg-provider/1","op":"install","external_id":"1001","name":"snake","version":"1.0.0","stage_dir":"/abs/path","offline":false}`
  - `{"protocol":"vibe-pkg-provider/1","op":"uninstall","external_id":"1001","name":"snake","version":"1.0.0","app_root":"/abs/path"}`
- **Responses on child `stdout`:**
  - Error on any op: `{"protocol":"vibe-pkg-provider/1","ok":false,"code":"not_found|...","message":"..."}` (`code == "not_found"` maps to `ProviderError::NotFound`; any other error or non-zero exit maps to `ProviderError::Operational` with redacted/bounded message).
  - `info`: `{"protocol":"vibe-pkg-provider/1","ok":true,"provider_id":"steam","title":"...","capabilities":[...]}`
  - `search`: `{"protocol":"vibe-pkg-provider/1","ok":true,"hits":[{"external_id":"1001","name":"snake","version":"1.0.0","title":"Terminal Snake","description":"...","keywords":["game"]}]}` (host populates `ProviderSearchHit.group` from `cfg.namespace_group`; reject or filter any hit whose `name` or `version` fails `PackageName` / `semver::Version`).
  - `versions`: `{"protocol":"vibe-pkg-provider/1","ok":true,"name":"snake","versions":["1.0.0","1.1.0"]}`
  - `resolve` (flat top-level fields): `{"protocol":"vibe-pkg-provider/1","ok":true,"external_id":"1001","name":"snake","version":"1.0.0","title":"Terminal Snake","description":"...","license":"UPL-1.0","commands":[{"name":"snake","executable":"command:python3","args":["$app_root/snake.py"],"gui":false}]}`
  - `install`: zero or more JSONL lines `{"event":"progress","message":"...","bytes":2048,"total":4096}` relayed to `on_progress`, followed by final JSON line `{"protocol":"vibe-pkg-provider/1","ok":true,"installed_files":["snake.py"]}`.
  - `uninstall`: `{"protocol":"vibe-pkg-provider/1","ok":true}`.

## Exact Deliverables
1. **`BoundProviderClient` & `CliTransport` (`provider/protocol.rs`, `provider/transport.rs`):**
   - `BoundProviderClient::open(settings, cfg, enabled)`: refuses `ProviderError::Disabled` if `!enabled`; loads `Index::load(settings)` and looks up `cfg.provider_package`; inspects the installed package's `[[package_provider]]` matching `cfg.provider_id` (refusing `ProviderError::UnsupportedTransport` if `transport` is `Http` or `Grpc`!); resolves `app_root(&installation, &storage)` + `resolve_launcher(&launcher_decl, &TemplateVars { app_root, vibe_home, project_root: None }, ...)` (`ResolvedLauncher`).
   - Spawns `ResolvedLauncher.program` with `ResolvedLauncher.args` + `"--vibe-provider-rpc"`, `Command::env_clear()`, passing only safe OS lookup vars (`PATH`, `PATHEXT`, `SystemRoot`, `SYSTEMDRIVE`, `WINDIR`, `PYTHONIOENCODING=utf-8`, `PYTHONUTF8=1`, `LANG=C.UTF-8`) + isolated `<settings>/providers/runtime/<provider_id>/` for `HOME`/`USERPROFILE`/`TMPDIR`/`TEMP`/`TMP` (plus non-secret `ResolvedLauncher.env`).
   - Enforces `offline` check (`if offline { return Err(ProviderError::Offline { ... }); }` before spawning!), wall-clock deadline (`15s` metadata, `300s` install/uninstall), and concurrent stdout (`2 MiB`) / stderr (`64..256 KiB`) reader threads, killing and reaping the child on timeout or overflow.
2. **Staged `ResolvedPackage` Synthesis (`provider/synthesize.rs`):**
   - `stage_resolved_package`: validates `resolved.namespace_group == cfg.namespace_group`, valid `PackageName` & `semver::Version` (and if `resolve` was called with `Some(req)`, verify `req.matches(&version)`!), non-empty `commands`, allowlisted `executable` (`"$app_root/<safe-rel-path>"` or `"command:python3" | "command:python" | "command:sh" | "command:node"`), and safe `$app_root/<safe-rel-path>` references in `args`.
   - Creates temp `payload_dir`, invokes `install` RPC into `payload_dir`, walks `payload_dir` rejecting symlinks/reparse points and missing `$app_root/<rel>` files (setting `0o755` on Unix for `$app_root/<rel>` executables), packs deterministic `payload.tar.gz` + SHA-256 into retained `<settings>/providers/sources/<provider_id>/<name>/v<version>/`, writes a valid `vibe.toml` (`[package]` `kind = "app"`, `[application]` `id = "<name>"`, `[[installer_options]]` for `(platform, arch)` with `[installer_options.installation]` `type = "tar_gz"`, `source = "payload.tar.gz"`, `sha256 = "<hex>"`, `launchers`, and `public_commands`), parses via `Manifest::read`, and returns `crate::from_manifest(manifest, retained_dir, PackageCoordinate { group, name })`!
3. **Provenance Sidecar & Registry Sync (`provider/ledger.rs`, `provider/registry_sync.rs`):**
   - `<settings>/providers/installations.json` (`0600` atomic temp+rename): `record_provider_installation`, `remove_provider_installation_record`, `load_provider_installations`, `active_dependents_of_provider`.
   - `sync_installed_provider_registries` & `unregister_provider_registries` using `vibe_core::global_registry::mutate_registry_file_locked`, preserving `enabled = false`, removing retired provider IDs on upgrade, keeping rows if a newer version of the same provider `group/name` is already active in `Index`, and refusing `ProviderError::HasDependents` when live dependent games exist!
4. **Self-Contained Integration Tests (`crates/vibe-app/tests/external_provider_engine.rs`):**
   - Self-contained fake Python/shell provider app installed via `vibe_app::install` → `sync_installed_provider_registries` → `BoundProviderClient::open` → `search`, `versions`, `resolve`, `stage_resolved_package` → `vibe_app::install` of a Python game → execute the generated PATH shim directly and verify output without provider running → `1.0.0 -> 1.1.0` update → dependent refusal on `unregister_provider_registries` → `notify_uninstall` + `vibe_app::uninstall` → negative security witnesses (`$app_root/../../escape` rejected, symlink in `stage_dir` rejected, `Http` transport rejected with zero spawn, `offline = true` & `enabled = false` zero spawn, oversize stdout / timeout killed).

## Mandatory Gates Before `worker_done`
1. `rustfmt --check --edition 2024` on all touched/created `.rs` files, and `wc -l` strictly `< 600` on each.
2. `TMPDIR=/tmp cargo test --locked -p vibe-app --test external_provider_engine` and `TMPDIR=/tmp cargo test --locked -p vibe-app --lib`
3. `TMPDIR=/tmp cargo run --locked -p xtask -- fs-guard check` (0 stale, 0 violations) and `TMPDIR=/tmp cargo run --locked -p xtask -- conform check` (0 new).
4. Commit cleanly on `rpp/RPP-03` (`feat(app): implement vibe-pkg-provider/1 client, staged synthesis, and provenance ledger`), ZERO AI attribution, NO `git push`, and call `orca orchestration worker_done`.
