# Frozen Mode 2 Contract (Gate F Rev 2) — `repo-packages-and-providers-2026-12`

- **VibeSDD Change:** `chg-8f1569ab24a8d9fcd767e1118b99fb16`
- **Owning Spec:** `vibevm/vibespecs/common/PROP-097-repo-packages-and-ecosystem-providers.xml`
- **Line-Cap Rule:** Every touched or created **authored** `.rs` file (excluding codegen outputs under `/generated/`, per `conform.toml:25`) MUST stay strictly `< 600` physical lines (`wc -l`). Baseline files at `>= 580` lines (`document.rs` 582, `document/validation.rs` 585, `project.rs` 597, `global_registry.rs` 595, `main.rs` 594, `cli/pkg.rs` 596, `cli/app.rs` 598, `commands/search.rs` 585, `commands/outdated.rs` 599, `commands/registry/publish.rs` 599) MUST extract submodules before adding new arms/flags.

---

## 1. Wave 1 Core Vocabulary, Schemas & Locked Registry Writer (`RPP-01`)

### 1.1 `PackageKind::Repo` (`kind = "repo"`) & Complete Parity Closure
- Append `"repo"` after `"remap"` in `formats/vocabularies.json` (10 kinds total).
- Update `schemas/extensions_report.jtd.json`, `schemas/doc_manifest.jtd.json`, `schemas/index_cli/e1/list_report.jtd.json` (prose), `schemas/self_apply_report.jtd.json` (add `"provider"` to registry type enum AND optional `"provided_by": { "type": "string" }` on registry rows), `crates/vibe-cli/resources/package-tree.schema.v1.json`, and `package-tree.schema.v2.json`.
- Run `TMPDIR=/tmp cargo run --locked -p xtask -- codegen` (never hand-edit `/generated/`).
- Update `crates/vibe-core/src/package_ref/kind.rs` (`PackageKind::Repo`, `ALL: [PackageKind; 10]`, `pub const fn is_repo(self) -> bool`), `crates/vibe-core/src/package_ref/tests.rs`, `crates/vibe-core/src/error.rs`, `crates/vibe-wire/src/behaviour/vocabularies.rs`, `crates/vibe-wire/tests/{vocabulary_parity.rs,open_vocabulary.rs}`, `crates/vibe-index/src/{scanner/manifest.rs,cli/list.rs,cli/search.rs}`, `crates/vibe-doc/src/{manifest/card.rs,media/placeholder.rs}`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-cli/src/{cli.rs,cli/init.rs,cli/pkg.rs,cli/pkg/discovery.rs,commands/extensions.rs,commands/init/kinds.rs,commands/init/prompts.rs}`, `xtask/src/{batch_review/refs.rs,codegen/vocabulary/tests.rs}`, `VIBEVM-SPEC.md` (§4.1 + inline lists + glossary), `vibevm/vibespecs/common/PROP-000.xml`, and `vibevm/vibespecs/boot/00-core.xml` (`"ten installable kinds"`).

### 1.2 Top-Level `[[repository]]` & `[[package_provider]]` in `vibe.toml`
- **Top-level `[[repository]]` (`Manifest.repository: Vec<RepoEntryDecl>` in `crates/vibe-core/src/manifest/package/repo_decl.rs`):**
  ```rust
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(deny_unknown_fields)]
  pub struct RepoEntryDecl {
      pub alias: String,
      #[serde(rename = "type")]
      pub registry_type: RegistryType, // Monorepo | Github | Gitverse | Localdir | Spot (Provider forbidden here!)
      #[serde(default, skip_serializing_if = "Option::is_none")]
      pub url: Option<String>,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      pub index_url: Option<String>,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      pub carrier: Option<crate::spot::SpotCarrier>,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      pub repo_id: Option<String>,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      pub depth: Option<u32>,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      pub access_file: Option<String>, // Validated single-file relative path, no `..`, only for Spot without `carrier = "raw"`
  }
  ```
  - **Positive allowlist on `kind = "repo"` (`H5`):** When `package.kind == PackageKind::Repo`, `repository` MUST be non-empty (`>= 1`), and ONLY `[package]`, `[compatibility]`, and `[[repository]]` are permitted on `Manifest` — every other top-level `Manifest` field (`project`, `workspace`, `requires`, `requires_any`, `recommends`, `suggests`, `features`, `boot_snippet`, `skill`, `mcp_server`, `binary`, `extension`, `mechanism`, `application`, `installer_options`, `package_provider`, `remap`, `documents`, `compile`, `processes`, `bootstrap`, `registry`, `mirror`, `override`, `policy`, `source_policy`) MUST be empty/`None`! Conversely, `[[repository]]` is rejected when `package.kind != Repo`.
- **Top-level `[[package_provider]]` (`Manifest.package_provider: Vec<PackageProviderDecl>` in `crates/vibe-core/src/manifest/package/provider_decl.rs`):**
  ```rust
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(deny_unknown_fields)]
  pub struct PackageProviderDecl {
      pub id: String,
      pub title: String,
      pub namespace_group: Group,
      pub protocol: String, // must equal "vibe-pkg-provider/1"
      #[serde(default)]
      pub capabilities: Vec<String>,
      pub transport: ProviderTransportDecl,
  }
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
  pub enum ProviderTransportDecl {
      Cli { launcher: String },
      Http { url: String },
      Grpc { endpoint: String },
  }
  ```
  - Allowed ONLY when `package.kind == PackageKind::App` and `application.is_some()`.
  - `id`: lowercase LDH `[a-z][a-z0-9-]{1,31}` (no trailing `-`), disjoint from all 10 `PackageKind` names and `["default", "vibespecs", "http", "https", "file", "git", "spot", "tg"]`.
  - `namespace_group`: MUST NOT equal `"org.vibevm"` or start with `"org.vibevm."` unless the declaring `package.group` itself equals `"org.vibevm"` or starts with `"org.vibevm."`.
  - When `transport` is `Cli { launcher }`, EVERY `[[installer_options]]` entry in the manifest MUST declare a non-GUI launcher with `id == launcher` (`M4`).

### 1.3 `RegistrySection`, `RegistryType::Provider`, and Shared Locked Atomic Writer
- `RegistrySection` gains:
  ```rust
  pub provided_by: Option<String>, // validated "<group>/<name>@<semver>"
  pub provider: Option<ProviderRegistryConfig>,
  ```
  where:
  ```rust
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  pub struct ProviderRegistryConfig {
      pub provider_id: String,
      pub namespace_group: Group,
      pub provider_package: String, // "<group>/<name>@<semver>"
  }
  ```
- `RegistryType` gains `Provider` (`"provider"`), with `RegistryType::is_git(self)` returning `false` for `Localdir | Spot | Provider` (`crates/vibe-core/src/manifest/project/registry_type.rs:115`)!
- Update ALL `RegistrySection` struct literals and `RegistryType` dispatch sites across `vibe-core`, `vibe-registry` (`multi_registry_resolver/catalog.rs`, `git_failure/roster.rs`, test fixtures), `vibe-doc`, `vibe-package-source` (test literal only; never touch `fence_tests.rs` or deps!), and `vibe-cli` (`registry/config`, `workspace_tui/repos`, `vvm/site`, `registry/publish`, `registry/mirror`, `tg_spot/copy`, `commands/search.rs` temporary skip arm replaced in `RPP-05`) so Wave 1 passes `cargo check --locked --workspace --all-targets` independently!
- **Shared Locked Atomic `registry.toml` Mutator (`crates/vibe-core/src/global_registry/atomic_lock.rs`, owned by `RPP-01`):**
  ```rust
  pub fn mutate_registry_file_locked<T, F>(reg_path: &Path, f: F) -> std::result::Result<T, GlobalRegistryError>
  where
      F: FnOnce(&mut GlobalRegistryConfig) -> std::result::Result<T, GlobalRegistryError>;
  ```
  Acquires an OS advisory file lock on `<reg_path>.lock`, loads `GlobalRegistryConfig` (defaulting to empty if `reg_path` does not exist yet), runs `f(&mut cfg)`, renders via `toml_preserve::render_preserving`, writes to a sibling temporary file, fsyncs, and atomically renames over `reg_path`! Both `RPP-02` and `RPP-03` MUST use `mutate_registry_file_locked` for all `registry.toml` writes.

---

## 2. Frozen Wave 2a API (`RPP-02`, `crates/vibe-registry`)

### 2.1 `crates/vibe-registry/src/vibepkg.rs`
```rust
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PackedVibepkg {
    pub group: Group,
    pub name: String,
    pub version: semver::Version,
    pub kind: PackageKind,
    pub output_path: PathBuf,
    pub archive_sha256: String, // 64 lowercase hex chars
    pub tree_sha256: String,    // "sha256:<64 hex>"
    pub secret_bearing: bool,
}

pub struct VerifiedArchiveStage {
    pub stage_dir: tempfile::TempDir, // 0700 private directory
    pub manifest: Manifest,
    pub archive_sha256: String,       // 64 lowercase hex chars
    pub tree_sha256: String,          // "sha256:<64 hex>"
    pub origin_locator: String,       // e.g. "vibepkg:sha256:<archive_sha256>" or canonical t.me URL
}

impl VerifiedArchiveStage {
    /// Promotes non-secret packages into `store_root`. Refuses with `RegistryError`
    /// if `manifest` is `kind = "repo"` carrying any `access_file` (`H1` hard fence!).
    pub fn into_store(self, store_root: &Path) -> Result<CachedPackage, RegistryError>;
}

pub fn pack_vibepkg(source_dir: &Path, out_file: &Path, force: bool) -> Result<PackedVibepkg, RegistryError>;
pub fn extract_verified_archive(archive_path: &Path) -> Result<VerifiedArchiveStage, RegistryError>;
pub fn stage_from_fetched_message(fetched: crate::spot::share_link::FetchedMessagePackage) -> Result<VerifiedArchiveStage, RegistryError>;
```
- `pack_vibepkg` validates `Manifest::read`, validates any referenced `access_file` via `serde_json::from_slice::<vibe_core::spot::SpotAccessFile>(&bytes)` (redacting parse errors so raw secret bytes are never interpolated — `H3`!), excludes `.git`, `.vibe`, and `target`, self-decodes to verify `tree_sha256`, refuses existing `out_file` unless `force`, and writes `0600` (Unix) / `vibe_safefs::windows_private_file` (Windows) when `secret_bearing`.
- `extract_verified_archive` caps compressed input at `256 MiB` AND total decompressed stream bytes (`M2`), sniffs gzip (`1f 8b`) vs ZIP (`50 4b 03 04`), unpacks into a `0700` temp dir, and parses `Manifest`.

### 2.2 `crates/vibe-registry/src/repo_packages.rs` (and `repo_packages/**`)
```rust
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledRepoPackageReceipt {
    pub schema: u32, // 1
    pub group: Group,
    pub name: String,
    pub version: semver::Version,
    pub content_hash: String,
    pub source_origin: String, // redacted safe origin (never private invite URL)
    pub description: Option<String>,
    pub owned_registries: Vec<OwnedRegistryRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedRegistryRecord {
    pub alias: String,
    pub registry_type: RegistryType,
    pub spot_repo_id: Option<String>,
    pub spot_key_ref: Option<String>,
    pub has_plain_locator: bool,
}

pub struct RepoSpotOnline<'a> {
    pub account_alias: Option<&'a str>,
    pub transport: &'a dyn crate::spot::transport::TelegramTransport,
    pub join_consent: &'a mut dyn crate::spot::peers::JoinConsentPrompt,
}

pub fn enroll_repo_package(
    settings_dir: &Path,
    reg_path: &Path,
    effective_protected_aliases: &std::collections::BTreeSet<String>,
    stage_root: &Path,
    manifest: &Manifest,
    content_hash: &str,
    source_origin: &str,
    offline: bool,
    spot_online: Option<RepoSpotOnline<'_>>,
) -> Result<InstalledRepoPackageReceipt, RegistryError>;

pub fn list_installed_repo_packages(
    settings_dir: &Path,
) -> Result<Vec<InstalledRepoPackageReceipt>, RegistryError>;

pub fn uninstall_repo_package(
    settings_dir: &Path,
    reg_path: &Path,
    target: &str, // "<group>/<name>" or unambiguous bare "<name>"
    keep_repo: bool,
) -> Result<InstalledRepoPackageReceipt, RegistryError>;

#[allow(clippy::too_many_arguments)]
pub fn export_spot_repo_package(
    settings_dir: &Path,
    reg_path: &Path,
    repo_alias: &str,
    group: &Group,
    pkg_name: &str,
    version: &semver::Version,
    description: Option<&str>,
    out_file: &Path,
    force: bool,
) -> Result<PackedVibepkg, RegistryError>;
```
- **Spot online/offline contract (`Gate F §2`):** Any `Spot` entry in `enroll_repo_package` requires `offline == false` AND `spot_online.is_some()` to verify live repo head (and join private invite with consent), matching `import_spot_repo_from_source` / `add_unencrypted_repo_by_link`; pure `Git` / `Localdir` entries require no `spot_online`.
- **Atomic lock & GC (`H2`, `H4`):** Uses `vibe_core::global_registry::mutate_registry_file_locked(reg_path, ...)`, refuses collisions with `default`, `vibespecs`, `effective_protected_aliases` (site-layer names), and manual/foreign-owned rows in `reg_path`. On upgrade of the same `<group>/<name>`, removes any previously owned aliases dropped in the new version and preserves `enabled = false` on surviving aliases. On uninstall, deletes `<settings>/tg/private/keys/<key_ref>.json` and `<settings>/tg/private/locators/<alias>/<repo_id>` ONLY when unreferenced across all remaining `reg_path` rows and all remaining receipts.

---

## 3. Frozen Wave 2b API (`RPP-03`, `crates/vibe-app/src/provider/`)

```rust
// Re-exported at `vibe_app::provider::*`
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("package `{query}` not found in provider `{provider_id}`")]
    NotFound { provider_id: String, query: String },
    #[error("provider `{provider_id}` uses unsupported transport `{transport}`")]
    UnsupportedTransport { provider_id: String, transport: String },
    #[error("provider `{provider_id}` is unavailable in offline mode")]
    Offline { provider_id: String },
    #[error("provider `{provider_id}` is disabled")]
    Disabled { provider_id: String },
    #[error("provider `{provider_id}` cannot be uninstalled while dependent packages remain: {dependents:?}")]
    HasDependents { provider_id: String, dependents: Vec<String> },
    #[error("provider `{provider_id}` failed: {message}")]
    Operational { provider_id: String, message: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSearchHit {
    pub external_id: String,
    pub group: Group,
    pub name: String,
    pub version: semver::Version,
    pub title: Option<String>,
    pub description: Option<String>,
    pub keywords: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCommandSpec {
    pub name: String,
    pub executable: String, // "$app_root/<rel>" or "command:python3" | "command:python" | "command:sh" | "command:node"
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub gui: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderResolvedItem {
    pub provider_id: String,
    pub provider_package: String,
    pub namespace_group: Group,
    pub external_id: String,
    pub name: String,
    pub version: semver::Version,
    pub title: Option<String>,
    pub description: Option<String>,
    pub license: Option<String>,
    pub commands: Vec<ProviderCommandSpec>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderProgressEvent {
    pub message: String,
    pub bytes: Option<u64>,
    pub total: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderInstallationRecord {
    pub installation_key: String, // "<namespace_group>/<name>@<version>"
    pub provider_id: String,
    pub provider_package: String, // owning provider app key "<group>/<name>@<version>"
    pub external_id: String,
    pub namespace_group: Group,
    pub name: String,
    pub version: semver::Version,
}

pub struct BoundProviderClient { /* resolved from SettingsRoot + Index + ProviderRegistryConfig */ }

impl BoundProviderClient {
    /// Resolves ONLY from user/site `ProviderRegistryConfig` + `Index.installations[cfg.provider_package]`.
    /// Validates `ProviderTransportDecl::Cli` via `app_root` + `resolve_launcher` (returning `ResolvedLauncher`).
    pub fn open(settings: &SettingsRoot, cfg: &ProviderRegistryConfig, enabled: bool) -> Result<Self, ProviderError>;
    pub fn search(&self, query: &str, limit: usize, offline: bool) -> Result<Vec<ProviderSearchHit>, ProviderError>;
    pub fn versions(&self, query: &str, offline: bool) -> Result<Vec<semver::Version>, ProviderError>;
    pub fn resolve(
        &self,
        query: &str,
        version_req: Option<&semver::VersionReq>,
        platform: &str,
        arch: &str,
        offline: bool,
    ) -> Result<ProviderResolvedItem, ProviderError>;
    /// Runs `install` RPC into a staged payload dir, validates `$app_root` regular-file containment
    /// (zero symlinks/reparse points), packs `payload.tar.gz` + valid `vibe.toml` (`[installer_options.installation]`
    /// `type = "tar_gz"`, `source = "payload.tar.gz"`, `sha256 = ...`) under `<settings>/providers/sources/...`,
    /// and returns `vibe_app::from_manifest(...)` ready for ONE call to `vibe_app::install` by the caller!
    pub fn stage_resolved_package(
        &self,
        resolved: &ProviderResolvedItem,
        platform: &str,
        arch: &str,
        offline: bool,
        on_progress: Option<&dyn Fn(ProviderProgressEvent)>,
    ) -> Result<crate::ResolvedPackage, ProviderError>;
    pub fn notify_uninstall(&self, record: &ProviderInstallationRecord, app_root: &Path) -> Result<(), ProviderError>;
}

pub fn record_provider_installation(settings: &SettingsRoot, record: ProviderInstallationRecord) -> Result<(), ProviderError>;
pub fn remove_provider_installation_record(settings: &SettingsRoot, installation_key: &str) -> Result<Option<ProviderInstallationRecord>, ProviderError>;
pub fn load_provider_installations(settings: &SettingsRoot) -> Result<std::collections::BTreeMap<String, ProviderInstallationRecord>, ProviderError>;
pub fn active_dependents_of_provider(settings: &SettingsRoot, index: &crate::Index, provider_id: &str) -> Result<Vec<ProviderInstallationRecord>, ProviderError>;

/// Reconciles `type = "provider"` rows in `user_reg_path` after installing/upgrading `installed_key`
/// (`<group>/<name>@<version>`), using `mutate_registry_file_locked`. Preserves `enabled = false`,
/// removes retired provider IDs from an older version of `<group>/<name>`, and refuses foreign collisions.
pub fn sync_installed_provider_registries(
    settings: &SettingsRoot,
    user_reg_path: &Path,
    installed_key: &str,
    manifest: &Manifest,
) -> Result<Vec<String>, ProviderError>;

/// Checks `active_dependents_of_provider` (refusing with `ProviderError::HasDependents` if non-empty),
/// and removes `type = "provider"` rows owned by `group/name` (unless superseded by a still-installed newer version in `Index`).
pub fn unregister_provider_registries(
    settings: &SettingsRoot,
    user_reg_path: &Path,
    uninstalling_key: &str,
) -> Result<Vec<String>, ProviderError>;
```
- **Sanitized child environment (`H6`):** `CliTransport` uses `Command::env_clear()`, passing ONLY safe system lookup variables (`PATH`, `PATHEXT`, `SystemRoot`, `SYSTEMDRIVE`, `WINDIR`, `PYTHONIOENCODING=utf-8`, `PYTHONUTF8=1`, `LANG=C.UTF-8`), setting `HOME` / `USERPROFILE` / `TMPDIR` / `TEMP` / `TMP` to a private per-provider scratch directory `<settings>/providers/runtime/<provider_id>/` (NEVER exposing real user `$HOME`, SSH keys, cloud creds, or Vibe/Telegram secrets!), and allowlisting `command:` interpreters for provider-installed apps strictly to `command:python3`, `command:python`, `command:sh`, `command:node` (or `$app_root/<rel-path>`).

---

## 4. Wave 2c & Wave 3 Refinements (`RPP-04`, `RPP-05`, Closeout)

- **`RPP-04` Windows & POSIX Terminal Compatibility (`M6`):** `snake.py` uses `curses` on POSIX and falls back cleanly to `msvcrt` + ANSI terminal rendering on Windows when `curses` is absent, while `--self-test` and `--version` run identically on every OS without a TTY. `mini-steam-pkg/vibe.toml` uses valid `[installer_options.installation]` (`type = "tar_gz"`, `source = "payload.tar.gz"`, `sha256 = ...`) across Linux, macOS, and Windows targets.
- **`RPP-05` User/Site Provider Trust Boundary (`H5`) & Incomplete Lookup Safety (`M1`):**
  - Only `type = "provider"` rows originating from the **user** (`~/.vibe/registry.toml`) or **site** registry layers may be executed! Project-local `.vibe/registry.local.toml` or `vibe.toml` `type = "provider"` rows are refused before spawning any subprocess.
  - On bare `vibe install -g <name>`, if an enabled provider fails operationally (timeout/crash, as opposed to `ProviderError::NotFound`), fail closed rather than claiming uniqueness on another source (`M1`).
  - Both local `.vibepkg` and `tg_share_install.rs` use `extract_verified_archive` / `stage_from_fetched_message` and route `PackageKind::Repo` directly to `enroll_repo_package` BEFORE `into_store`, guaranteeing zero bearer secret writes to `<settings>/cache/` (`H1`)!
- **Wave 3b Live Telegram Operating Procedure (`M5`):**
  - Run only after all offline unit + CLI integration gates pass 100%.
  - Preflight `@olegchir` account status, create one private encrypted Spot repository with explicit `--op-id`, publish `org.arcade/mini-steam@1.0.0`, export `arcade-vault-repo-1.0.0.vibepkg` (`0600`) to `campaigns/repo-packages-and-providers-2026-12/demo/dist/` (gitignored so bearer secrets are NEVER committed to Git!), execute the full 4-step chain + `1.0.0 -> 1.1.0` update + uninstall/re-enroll verification, and record ONLY redacted IDs/hashes in `VERIFICATION-REPORT.md`.
