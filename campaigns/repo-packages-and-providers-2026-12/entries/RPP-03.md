# Entry `RPP-03` — External Package Provider Protocol (`vibe-pkg-provider/1`) & `vibe-app` Synthesis Engine

- **Wave:** 2b *(parallel with `RPP-02` & `RPP-04`, disjoint write set)*
- **Builder:** `vibevm-builder-7` (`claude-fable-5-2[1m]`), branch `rpp/RPP-03`
- **Spec Anchors:** `PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL`, `PROP-097#PROVIDER-APP-LIFECYCLE-AND-SEARCH`

## Owned Write Area
- `crates/vibe-app/src/provider.rs` and `crates/vibe-app/src/provider/**` (`protocol.rs`, `transport.rs`, `synthesize.rs`, `ledger.rs`, `registry_sync.rs`)
- `crates/vibe-app/src/lib.rs` (re-exporting `provider` module APIs)
- `crates/vibe-app/tests/external_provider_engine.rs`

## Exact Deliverables
1. **Protocol DTOs & Transport Boundary (`provider/protocol.rs`, `provider/transport.rs`):**
   - Typed `vibe-pkg-provider/1` requests/responses (`info`, `search`, `versions`, `resolve`, `install` with JSONL `progress` lines, `uninstall`).
   - `ProviderTransport` enum/trait implementing `CliTransport` now and refusing reserved `Http` / `Grpc` transports cleanly with `ProviderError::UnsupportedTransport` before spawning or mutating state.
   - `CliTransport`: resolves the exact installed provider `Installation` from `Index` (`provider_package`), computes `app_root` + `resolve_launcher` (handling both native binaries and `command:python3` + `$app_root/script.py`), spawns with `--vibe-provider-rpc`, `env_clear()` + curated OS bootstrap variables, piped `stdin` JSON request, bounded concurrent stdout/stderr readers (`2 MiB` / `64..256 KiB`), wall-clock timeout + process reap, and `--offline` guard.
2. **Confinement & Staged `ResolvedPackage` Synthesis (`provider/synthesize.rs`):**
   - Enforces `namespace_group` ownership, valid `PackageName` & `semver::Version`, safe public command names, and strict `$app_root/<rel-path>` / `command:<tool>` launcher confinement (no `..`, no absolute escape, no symlinks/reparse points in staged `payload_dir`, `+x` on Unix for `$app_root/...` executables).
   - Packages verified `payload_dir` into `<settings>/providers/sources/<provider_id>/<name>/v<version>/{payload.tar.gz, vibe.toml}` and builds `vibe_app::ResolvedPackage::from_manifest(...)` so `vibe_app::install` commits a genuine owned slot, `Index` entry, and cross-platform PATH proxy/shim!
3. **Provenance Ledger & `registry.toml` Registration Sync (`provider/ledger.rs`, `provider/registry_sync.rs`):**
   - `<settings>/providers/installations.json` (`0600` atomic write) tracking `installation_key -> ProviderInstallationRecord` + reverse-dependency lookup (`dependents_of_provider`), provider `uninstall` RPC pre-hook helper, and `sync_installed_provider_registries` / `unregister_provider_registries` updating `type = "provider"` rows (`provided_by`) in `registry.toml` while refusing foreign alias/namespace collisions and preserving `enabled = false`.
4. **Witness Suite (`crates/vibe-app/tests/external_provider_engine.rs`):**
   - Tests both a Python-script provider and a shell/binary provider end-to-end through `vibe_app::install`, verifying PATH shim execution of the installed Python app without invoking the provider at runtime, `versions` + `1.0.0 -> 1.1.0` update, provider `uninstall` RPC hook, dependent-app refusal when removing the provider, `$app_root` path-escape refusal, timeout/oversize stdout kill, and `--offline` zero-spawn.
