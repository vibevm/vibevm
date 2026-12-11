# Frozen Mode 2 Contract — `repo-packages-and-providers-2026-12`

- **VibeSDD Change:** `chg-8f1569ab24a8d9fcd767e1118b99fb16`
- **Owning Spec:** `vibevm/vibespecs/common/PROP-097-repo-packages-and-ecosystem-providers.xml`
- **Hard Line Cap:** Every touched or created `.rs` file MUST stay strictly `< 600` physical lines (`wc -l`). Files listed at `>= 480` lines in the Mode 1 audits MUST delegate new logic to extracted child modules rather than growing past `590` lines.

---

## 1. Vocabulary & Manifest Contracts (`RPP-01`)

### 1.1 `PackageKind::Repo` (`kind = "repo"`)
- Append `"repo"` after `"remap"` in `formats/vocabularies.json` (`package_kind` array, 10 items total).
- Add `PackageKind::Repo` (`as_str() => "repo"`, `PackageKind::ALL: [PackageKind; 10]`, `pub const fn is_repo(self) -> bool`).
- Run `cargo xtask codegen` so `crates/vibe-wire/src/generated/**` updates cleanly from canonical schemas (`schemas/extensions_report.jtd.json`, `schemas/doc_manifest.jtd.json`, `crates/vibe-cli/resources/package-tree.schema.v1.json`, `package-tree.schema.v2.json`), and update every parity site enforced by `crates/vibe-wire/tests/vocabulary_parity.rs` (including `VIBEVM-SPEC.md` §4.1, `PROP-000.xml`, `vibevm/vibespecs/boot/00-core.xml` `"ten installable kinds"` + parity test needle).

### 1.2 `[[repository]]` in `kind = "repo"` Manifests (`vibe_core::manifest::RepoEntryDecl`)
```toml
[[repository]]
alias = "arcade-vault"          # Required valid registry alias (not "default" or "vibespecs")
type = "spot"                   # "monorepo" | "github" | "gitverse" | "localdir" | "spot" ("torrent" reserved -> clear unsupported error in v1)
url = "https://..."             # Required for Git/localdir and plain Spot; omitted when `access_file` is set
index_url = "https://..."       # Optional for Git registries ("none" allowed)
carrier = "raw"                 # Optional for plain Spot
repo_id = "..."                 # Optional expected Spot repo_id
depth = 20                      # Optional Spot depth
access_file = "spot-access.json" # Optional package-relative regular file path (valid only when `type = "spot"`, mutually exclusive with `carrier = "raw"`)
```
- **Data-only enforcement:** When `package.kind == PackageKind::Repo`, at least one `[[repository]]` entry is required, and ALL executable/content tables (`application`, `installer_options`, `package_provider`, `binary`, `mcp_server`, `boot_snippet`, `extension`, `mechanism`, `skill`, `remap`, `documents`, `sources`, `requires`, `recommends`) MUST be absent (reject during `Manifest` validation). Conversely, `[[repository]]` is forbidden on non-`Repo` kinds.

### 1.3 `[[package_provider]]` in `kind = "app"` Manifests (`vibe_core::manifest::PackageProviderDecl`)
```toml
[[package_provider]]
id = "steam"                        # Lowercase LDH `[a-z][a-z0-9-]*`, len 2..=32; forbidden: any PackageKind name + ["default","vibespecs","http","https","file","git","spot","tg"]
title = "Mini-Steam Store"
namespace_group = "io.arcade.steam" # Valid `Group`; cannot equal "org.vibevm" or start with "org.vibevm." unless `package.group` itself starts with "org.vibevm."
protocol = "vibe-pkg-provider/1"    # Exact v1 protocol tag
capabilities = ["search", "resolve", "versions", "install", "uninstall"]

[package_provider.transport]
kind = "cli"                        # Tagged enum `ProviderTransportDecl`: `Cli { launcher: String }`, `Http { url: String }`, `Grpc { endpoint: String }`
launcher = "mini-steam-provider"    # For `Cli`: must match a launcher ID declared in `[application]` / `[[installer_options]]`
```
- Allowed ONLY on `package.kind == PackageKind::App` with `[application]`. Duplicate `id` or `namespace_group` within a manifest is a validation error.

### 1.4 `RegistrySection` Provenance & `RegistryType::Provider`
- Add `pub provided_by: Option<String>` to `RegistrySection` (and `Raw` in `crates/vibe-core/src/manifest/project/spot.rs`, `#[serde(default, skip_serializing_if = "Option::is_none")]`), validated when `Some` to have `<group>/<name>@<semver>` shape.
- Add `RegistryType::Provider` (`"provider"`) and `pub provider: Option<ProviderRegistryConfig>` on `RegistrySection`:
  ```rust
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  pub struct ProviderRegistryConfig {
      pub provider_id: String,
      pub namespace_group: Group,
      pub provider_package: String, // "<group>/<name>@<version>"
  }
  ```
  Serialized as flat `provider_id`, `namespace_group`, `provider_package` keys on `type = "provider"` `[[registry]]` tables in `registry.toml` (with no `url` key on disk, `url: String::new()` in memory, just like `RegistryType::Spot`).
- Non-provider registry consumers (`multi_registry_resolver`, `registry config list`, `workspace_tui/repos`, `vvm/site`, `schemas/self_apply_report.jtd.json`) handle `RegistryType::Provider` explicitly without falling through to `git clone`.

---

## 2. `.vibepkg` & `kind = "repo"` Enrollment Engine (`RPP-02`, `crates/vibe-registry`)

### 2.1 `.vibepkg` Packing & Verification (`crates/vibe-registry/src/vibepkg.rs`)
- `pack_vibepkg(source_dir: &Path, out_file: &Path, force: bool) -> Result<PackedVibepkg>`:
  - Reads and validates `source_dir/vibe.toml` (`Manifest::read` + `require_package()`).
  - Stages/packs clean shippable files (skipping `.git`, `.vibe`, `target`) into deterministic gzipped tar bytes via `spot::wire::pack_package_dir`, self-decodes into a temp dir to verify canonical tree SHA-256 and validate every referenced `access_file` (via `SpotAccessFile::from_json_bytes`), and writes `out_file` atomically via same-dir temp file + rename (`0600` on Unix if `kind == Repo` with any `access_file`).
- `inspect_and_extract_local_archive(archive_path: &Path, temp_parent: &Path) -> Result<ExtractedArchive>`:
  - Enforces bounded file size (`<= 256 MiB`), sniffs gzip (`1f 8b`) vs ZIP (`50 4b 03 04`) magic bytes regardless of `.vibepkg` / `.tar.gz` / `.zip` extension, extracts into a `0700` temp directory via Spot's hardened tar/zip decoders (`spot::wire`), validates `vibe.toml`, and computes both `archive_sha256` and canonical `tree_sha256`.

### 2.2 Secret-Aware `repo` Package Enrollment & Spot Export (`crates/vibe-registry/src/repo_packages/`)
- **Receipt ledger:** `<settings>/repos/installed/<group>__<name>.json` (`0600`, atomic temp+rename):
  ```rust
  pub struct InstalledRepoPackageReceipt {
      pub schema: u32, // 1
      pub group: Group,
      pub name: String,
      pub version: semver::Version,
      pub content_hash: String,
      pub source_origin: String, // e.g. "vibepkg:sha256:..." or registry URL
      pub description: Option<String>,
      pub owned_registries: Vec<OwnedRegistryRecord>,
  }
  pub struct OwnedRegistryRecord {
      pub alias: String,
      pub registry_type: RegistryType,
      pub spot_repo_id: Option<String>,
      pub spot_key_ref: Option<String>,
      pub has_plain_locator: bool,
  }
  ```
- **Enrollment (`enroll_repo_package`):**
  1. Preflight all `[[repository]]` entries against `~/.vibe/registry.toml`: reject reserved aliases (`default`, `vibespecs`), duplicate aliases in the same package, unsupported `torrent` / unknown transport, or any existing `[[registry]]` row in `registry.toml` whose `name == alias` and whose `provided_by` is `None` or belongs to a DIFFERENT `<group>/<name>`! (Upgrading/reinstalling the SAME `<group>/<name>` may update its own rows and preserves an existing `enabled = false`).
  2. Never insert a `kind = "repo"` package carrying `access_file` into `<settings>/cache/`! Read `access_file` directly from the `0700` private extraction stage, validate `SpotAccessFile`, connect & verify live head when online (honoring `JoinConsentPrompt` / `--yes`; refusing cleanly under `--offline` before writing keys or rows), store secrets via Spot's existing `<settings>/tg/private/keys/<key_ref>.json` (`store_repo_key`), construct secret-free `RegistrySection` rows with `provided_by = Some("<group>/<name>@<version>")`, write the receipt, and atomically replace `registry.toml` (`toml_preserve`).
- **Uninstallation (`uninstall_repo_package`):**
  1. Load receipt by `<group>/<name>` (or unique bare `name` among installed `repo` receipts).
  2. Remove rows from `registry.toml` where `name == owned.alias` and `provided_by` matches `<group>/<name>@...` (if `keep_repo == true`, strip `provided_by` instead of removing the row).
  3. Re-scan remaining `registry.toml` rows and remaining receipts: for each removed `spot_key_ref` referenced nowhere else, delete `<settings>/tg/private/keys/<key_ref>.json` (and plain locator `<settings>/tg/private/locators/<alias>/<repo_id>` if `has_plain_locator`). Remove the receipt file.
- **Export from Enrolled Spot Repo (`export_spot_repo_package`):**
  - Reads `alias` from `registry.toml` + Spot private key store (`<settings>/tg/private/keys/<key_ref>.json` or plain URL), builds a `0700` temp package directory with `vibe.toml` (`kind = "repo"`) + `spot-access.json` (if encrypted), runs `pack_vibepkg` into `out_file` (`0600`), and deletes the temp directory immediately.

---

## 3. External Package Provider Protocol & Synthesis Engine (`RPP-03`, `crates/vibe-app/src/provider/`)

### 3.1 Wire Protocol `vibe-pkg-provider/1` (JSON over stdio)
- **Invocation:** Exact resolved launcher from `Index.installations[provider_package]` (`app_root` + `resolve_launcher` yielding `(program, prefix_args, cwd, launcher_env)`), invoked with `<prefix_args...> --vibe-provider-rpc`, `stdin` carrying one UTF-8 JSON object + `\n`, `env_clear()` + curated bootstrap env (`PATH`, `PATHEXT`, `SystemRoot`, `SYSTEMDRIVE`, `WINDIR`, `TEMP`, `TMP`, `TMPDIR`, `HOME`, `USERPROFILE`, `LANG`, `LC_ALL`, `PYTHONIOENCODING=utf-8`, `PYTHONUTF8=1`, plus `launcher_env`).
- **Budgets:** Metadata ops (`info`, `search`, `resolve`, `versions`): 15s wall deadline, 2 MiB stdout, 64 KiB stderr. Lifecycle ops (`install`, `uninstall`): 300s wall deadline, 2 MiB stdout, 256 KiB stderr. Process killed and reaped on timeout/overflow.
- **Operations:**
  - `{"protocol":"vibe-pkg-provider/1","op":"info"}` → `{"protocol":"vibe-pkg-provider/1","ok":true,"provider_id":"steam","title":"...","capabilities":[...]}`
  - `{"protocol":"vibe-pkg-provider/1","op":"search","query":"snake","limit":20}` → `{"protocol":"vibe-pkg-provider/1","ok":true,"hits":[{"external_id":"snake","name":"snake","version":"1.0.0","title":"Terminal Snake","description":"...","keywords":["game"]}]}`
  - `{"protocol":"vibe-pkg-provider/1","op":"versions","query":"snake"}` → `{"protocol":"vibe-pkg-provider/1","ok":true,"name":"snake","versions":["1.0.0","1.1.0"]}`
  - `{"protocol":"vibe-pkg-provider/1","op":"resolve","query":"snake","version_req":"*","platform":"linux","arch":"x86_64"}` →
    ```json
    {
      "protocol": "vibe-pkg-provider/1",
      "ok": true,
      "external_id": "1001",
      "name": "snake",
      "version": "1.0.0",
      "title": "Terminal Snake",
      "description": "Classic terminal Snake game",
      "license": "MIT",
      "commands": [
        {
          "name": "snake",
          "executable": "command:python3",
          "args": ["$app_root/snake.py"],
          "gui": false
        }
      ]
    }
    ```
  - `{"protocol":"vibe-pkg-provider/1","op":"install","external_id":"1001","name":"snake","version":"1.0.0","stage_dir":"/path/to/payload","offline":false}` →
    - Optional preceding stdout lines: `{"event":"progress","message":"Downloading snake...","bytes":2048,"total":4096}`
    - Final stdout JSON object: `{"protocol":"vibe-pkg-provider/1","ok":true,"installed_files":["snake.py"]}`
  - `{"protocol":"vibe-pkg-provider/1","op":"uninstall","external_id":"1001","name":"snake","version":"1.0.0","app_root":"/path/to/installed/slot"}` → `{"protocol":"vibe-pkg-provider/1","ok":true}`
  - Error response on any op: `{"protocol":"vibe-pkg-provider/1","ok":false,"code":"not_found|...","message":"..."}` (mapped to typed `ProviderError::NotFound` vs operational failure; raw stderr/ secrets never echoed unchecked).

### 3.2 Validation, Staged `ResolvedPackage` Synthesis & Provenance Sidecar
- **Confinement checks before staging:**
  - `name` must parse as a valid `PackageName`; `version` must parse as `semver::Version`; coordinate is strictly `<registry_row.namespace_group>/<name>@<version>` (a provider can NEVER emit a different group!).
  - Every `commands[i]`: `name` is a safe command basename; `executable` is either `"command:<safe-tool>"` (e.g. `command:python3`, `command:sh`, `command:node`) or `"$app_root/<rel-path>"` (validated relative `RelPath`, no `..`); every `args` element referencing `$app_root/...` validates relative `RelPath` containment.
  - After `install` RPC writes into `payload_dir`, walk `payload_dir`: reject symlinks/reparse points, verify total size/file count, verify every referenced `$app_root/<rel-path>` exists as a regular file (and set `0755` on Unix when `executable` is `$app_root/<rel-path>`).
- **Retained Synthetic Package for `vibe_app::install`:**
  - Pack `payload_dir` into `<settings>/providers/sources/<provider_id>/<name>/v<version>/payload.tar.gz` (using `tar`+`flate2` or directory archive) and write a valid, self-contained `vibe.toml` at `<settings>/providers/sources/<provider_id>/<name>/v<version>/vibe.toml` with `[package] kind = "app"`, `[application] id = "<name>"`, and one `[[installer_options]]` for `(platform, arch)` using `archive = { source = "payload.tar.gz", sha256 = "<hex>" }` + `launchers` + `public_commands`!
  - Construct `vibe_app::ResolvedPackage::from_manifest(manifest, retained_dir, &coordinate)` and execute the real `vibe_app::install` pipeline! (This guarantees `Index`, `vibe-app-proxy` / script shims on `PATH`, `vibe app run`, `vibe app list`, `vibe update -g`, `vibe uninstall -g`, and pending-operation resume all work 100% natively with zero `Index` JTD changes!)
- **Provenance Sidecar (`<settings>/providers/installations.json`):**
  - Maps `installation_key` (`"<namespace_group>/<name>@<version>"`) → `{ provider_id, provider_package, external_id, namespace_group, name, version }`.
  - Consulted by:
    1. `vibe uninstall -g <app>`: if `<app>` is in `installations.json`, runs provider `uninstall` RPC first (if the provider is still installed & enabled; `--force` proceeds if provider is broken), removes `vibe-app` slot, and deletes the sidecar entry.
    2. `vibe uninstall -g <provider-app>`: checks if any active `Index.installations` entry is bound to `provider_id` in `installations.json`; if non-empty and `!cascade`, refuses with a deterministic list of dependent packages; if `cascade`, uninstalls dependents first, removes the provider `app`, and removes its `provided_by` row from `registry.toml`!
    3. `vibe app versions`, `vibe outdated -g`, `vibe update -g`: uses the recorded `provider_id` to query `versions` / `resolve` for the newest version and upgrade through the same staged synthesis!

---

## 4. CLI Routing & UX Contracts (`RPP-05`, `crates/vibe-cli`)

1. **New CLI Subcommands:**
   - `vibe pkg pack <DIR> [--output <FILE>] [--force]`
   - `vibe registry spot export-package <REPO> --group <GROUP> --name <NAME> [--version <VERSION>] [--output <FILE>] [--force]` (also available under `vibe tg spot export-package`).
2. **Direct Local Archive & Telegram Share Install (`global_mcp_dispatch.rs` & `tg_share_install.rs`):**
   - Recognize single local archive file operands (`*.vibepkg`, `*.tar.gz`, `*.zip`, or existing regular file path) before `PackageRef::parse`:
     - With `-g`: `PackageKind::Repo` → `enroll_repo_package`; `PackageKind::App` → `vibe_app::install` (+ auto-register `[[package_provider]]` if present!); `PackageKind::Remap` → existing remap install; other kinds → clear message suggesting project `vibe install` without `-g`.
     - Without `-g`: `PackageKind::Repo` → enroll in project-local `.vibe/registry.local.toml` (or refuse with `-g` hint if encrypted Spot requires user-global Spot store); ordinary dependency kinds → `admit_archive` into `store_root()` + `message_pin` → `install::run_direct`.
   - Fix `tg_share_install.rs` (`-g` branch) to use the exact same kind switch so `vibe install -g https://t.me/...` works for `kind = "repo"` as well as `kind = "app"`!
3. **Provider Install Routing (`global_mcp_dispatch.rs`, `personal.rs`, `app/short_name.rs`, `app/global/sources.rs`):**
   - Before `PackageRef::parse`: recognize `<provider_id>:<query>[@<version_req>]` whenever `<provider_id>` is NOT one of the 10 `PackageKind` strings and NOT `"mcp"` / URL scheme! Route directly to enabled `type = "provider"` row `name == provider_id` in effective registries (refuse cleanly if unknown, disabled, or `--offline`).
   - Support `--registry <name_or_path>` on `vibe install -g` / `vibe update -g`: if `<name_or_path>` is not an existing directory on disk and matches a configured `[[registry]]` `name` (such as `steam` or `arcade-vault`), scope resolution to that named registry!
   - Qualified `<namespace_group>/<name>[@<req>]`: if `<namespace_group>` matches an enabled `type = "provider"` row's `namespace_group`, resolve via that provider!
   - Bare `vibe install -g <name>[@<req>]`:
     - Gather native issued-alias candidates AND query `resolve` on all enabled `type = "provider"` rows in `registry.toml` (a provider row present & enabled in user `registry.toml` grants eligibility to its declared `namespace_group`).
     - `0` hits → clear not-found report naming registries & providers consulted; `1` hit → print `resolved <name> → <group>/<canonical>@<ver> (via provider <id>)` on stderr and install; `>= 2` hits across distinct origins → deterministic collision refusal (`exit 7`) naming `<provider>:<name>` and `<group>/<name>` alternatives!
4. **Companion Commands:**
   - `vibe search [--registry <name>] <query>`: in `commands/search.rs`, dispatch `RegistryType::Provider` via `commands/search/provider.rs` (skipping without child spawn under `--offline` or disabled), and deduplicate hits in `search/support.rs` by `(group, kind, name)` so `snake` from a provider never collides with or hides a different group's `snake`.
   - `vibe app run <package> [launcher]`: make `launcher` `Option<String>`; when omitted, pick the declared default launcher (or the sole launcher if `launchers.len() == 1`, refusing with available launcher IDs if ambiguous).
   - `vibe list -g [--kind <kind>] [--json]`: include installed `repo` receipts (`kind = "repo"`) and installed global `app`s (`kind = "app"`) without requiring or mutating an uninitialized personal user project!
   - `vibe outdated -g`: add `-g` / `--global` flag to `OutdatedArgs` delegating to global `app` outdated (including provider-backed apps via `versions` RPC!).
