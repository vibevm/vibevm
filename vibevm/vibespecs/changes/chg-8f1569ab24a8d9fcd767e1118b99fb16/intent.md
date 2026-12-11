# Intent — Repository Provider Packages (`.vibepkg` + `kind = "repo"`) & External Package Ecosystem Providers (`vibe-pkg-provider/1`)

Deliver the two synergistic capabilities defined in `PROP-097` so users can share encrypted or standard repositories as chat-distributable packages, install external package-ecosystem providers ("Steam inside VibeVM"), and resolve/search/install/update/uninstall applications seamlessly through those providers:

1. **Universal Portable Package Archive (`.vibepkg`) & Direct Archive Install:**
   - `vibe pkg pack <DIR> [--output <FILE.vibepkg>]` and `vibe registry spot export-package <REPO> --group <G> --name <N> [--version <V>] [--output <FILE.vibepkg>]` produce deterministic, verified single-file package archives (`0600` when carrying private Spot access credentials).
   - `vibe install [-g] <FILE.vibepkg|.tar.gz|.zip>` and `vibe install [-g] <https://t.me/...>` admit and dispatch `app`, `repo`, `remap`, and ordinary project packages cleanly without requiring `[application]` on non-app global packages.

2. **Declarative Repository Provider Packages (`PackageKind::Repo`, `kind = "repo"`):**
   - Admit `repo` as the 10th closed `PackageKind` across `formats/vocabularies.json`, `vibe-wire` codegen, and all `vocabulary_parity` surfaces.
   - `kind = "repo"` manifests are strictly non-executable (`[[repository]]` only; any executable/boot/hook/MCP/skill/remap table is rejected). Support ordinary Git registries (`monorepo`, `github`, `gitverse`, `localdir` + optional `index_url`) and Telegram Spot repositories (plain/raw and encrypted `vibe-spot-access/1`).
   - Private secret-aware ingestion imports encrypted Spot credentials directly into Spot's private key store (`<settings>/tg/private/keys/<key_ref>.json` and `<settings>/tg/private/locators/`) without leaving bearer keys in `<settings>/cache/`, writes a secret-free receipt under `<settings>/repos/installed/`, and stamps `provided_by = "<group>/<name>@<version>"` on every enrolled `[[registry]]` row in `registry.toml`.
   - `vibe uninstall -g <repo-pkg>` removes package-owned `provided_by` rows from `registry.toml` and garbage-collects orphaned Spot key files; `vibe list -g` composes installed `repo` and `app` entries cleanly.

3. **External Package Ecosystem Providers (`[[package_provider]]`, `RegistryType::Provider`, `vibe-pkg-provider/1`):**
   - An `app` package can declare `[[package_provider]]` (`id`, `title`, `namespace_group`, `protocol = "vibe-pkg-provider/1"`, `capabilities`, `transport = { kind = "cli", launcher = "..." }` with schema/enum extensibility reserved for `http` and `grpc` daemons).
   - Global installation of a provider `app` automatically registers a `type = "provider"` row in `~/.vibe/registry.toml` (`provider_id`, `namespace_group`, `provider_package`, `provided_by`); uninstalling refuses while dependent provider-installed apps remain (unless `--cascade`), then unregisters the row.
   - Support targeted `<provider>:<query>` (`vibe install -g steam:snake`), `--registry <provider>`, qualified `<namespace_group>/<name>`, and transparent bare-name resolution (`vibe install -g snake`) delegated to active external providers in `registry.toml`, synthesizing real `vibe-app` slots, cross-platform PATH shims (binaries & Python/shell scripts), `vibe app run <pkg> [launcher]`, `vibe search`, `vibe app versions`, `vibe outdated -g`, `vibe update -g`, and `vibe uninstall -g`.
