//! Consumer-side sections of a `vibe.toml` manifest.
//!
//! Every node — a plain project, a workspace member, a published package —
//! may carry consumer-side configuration: `[project]` identity, registries,
//! mirrors, overrides, the active stack, and LLM settings. The types here are
//! the building blocks of that role; they are assembled into the unified
//! [`Manifest`](super::Manifest) document, which owns the file I/O.
//!
//! Registries are a priority-ordered `[[registry]]` array, with optional
//! `[[mirror]]` entries for transparent fallback and `[[override]]` entries
//! that bypass the registry layer for specific pkgrefs. Schema:
//! `VIBEVM-SPEC.md` §7.5, [PROP-002 §2.2 / §2.3 / §2.4](../../../vibevm/vibespecs/modules/vibe-registry/PROP-002-decentralized-registry.xml).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#registry-model");

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[path = "project/spot.rs"]
mod registry_spot;
mod registry_type;
pub use registry_type::{RegistryType, RegistryTypeError};

/// `[project]` — the identity of a non-publishable consumer node.
///
/// A `vibe.toml` carrying this table is a plain project; one carrying
/// `[package]` is a publishable artifact. The two are mutually exclusive —
/// see [`Manifest::validate`](super::Manifest::validate).
///
/// ```
/// use vibe_core::manifest::{ProjectSection, SpecFormat};
///
/// let p: ProjectSection = toml::from_str(r#"
///     name = "my-app"
///     version = "0.1.0"
///     spec_format = "xml"
/// "#).unwrap();
/// assert_eq!(p.name, "my-app");
/// assert_eq!(p.spec_format, Some(SpecFormat::Xml));
/// assert!(p.authors.is_empty()); // `authors` defaults to empty
/// assert!(p.group.is_none());    // `group` defaults to absent
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-HOST-POLICY",
    r = 1
)]
pub struct ProjectSection {
    pub name: String,
    /// The project's reverse-DNS group (e.g. `org.vibevm.core`) — the group
    /// half of the workspace's **self coordinate**, the `<group>/<name>` a
    /// `spec://` address names to reach this project's authored `spec/` tree
    /// (B-031: the host is a package coordinate, not a reserved host token).
    /// Optional — a project with no `group` declares no self coordinate, so
    /// its authored tree is unreachable by `spec://` address (every spec://
    /// there must instead name a real package under `vibedeps/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<crate::Group>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<crate::PackageKind>,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch: Option<u32>,
    /// Default process for changes that do not name their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_mode: Option<super::ProcessMode>,
    /// Reproducible representation of spec documents materialised into
    /// `vibedeps/`. Absent means the operator default may supply the value;
    /// the install composition root finally falls back to [`SpecFormat::Mixed`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec_format: Option<SpecFormat>,
    /// Explicit host source interpretation; absent retains the legacy reader.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "super::source_descriptor::declared_sources"
    )]
    pub sources: Option<Vec<super::SourceDescriptor>>,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<super::PackageFormat>,
    #[serde(default, skip_serializing_if = "super::Materialization::is_default")]
    pub materialization: super::Materialization,
}

/// The representation of spec documents in materialised dependency slots.
///
/// ```
/// use vibe_core::manifest::SpecFormat;
///
/// let format: SpecFormat = toml::from_str(r#"value = "markdown""#)
///     .map(|wire: Wire| wire.value)
///     .unwrap();
/// assert_eq!(format, SpecFormat::Markdown);
/// assert_eq!(SpecFormat::default(), SpecFormat::Mixed);
///
/// # #[derive(serde::Deserialize)]
/// # struct Wire { value: SpecFormat }
/// ```
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpecFormat {
    /// Preserve every authored file and byte verbatim.
    #[default]
    Mixed,
    /// Convert XML spec documents to Markdown; keep Markdown sources.
    Markdown,
    /// Convert Markdown spec documents to XML; keep XML sources.
    Xml,
}

impl SpecFormat {
    /// Stable wire spelling used by the derived-slot manifest.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-045#SETTING")]
    pub const fn as_str(self) -> &'static str {
        match self {
            SpecFormat::Mixed => "mixed",
            SpecFormat::Markdown => "markdown",
            SpecFormat::Xml => "xml",
        }
    }

    /// Whether materialisation produces a derived tree rather than a
    /// source-identical mixed tree.
    pub const fn is_transformed(self) -> bool {
        !matches!(self, SpecFormat::Mixed)
    }
}

/// `[active]` — the workspace's currently-selected stack, if any.
///
/// ```
/// use vibe_core::manifest::ActiveSection;
///
/// let a: ActiveSection = toml::from_str(r#"stack = "rust-cli""#).unwrap();
/// assert_eq!(a.stack.as_deref(), Some("rust-cli"));
/// assert!(ActiveSection::default().stack.is_none());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActiveSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
}

/// `[llm]` — default provider and model for AI-assisted commands.
///
/// ```
/// use vibe_core::manifest::LlmSection;
///
/// let l: LlmSection = toml::from_str(r#"
///     default_provider = "anthropic"
///     default_model = "claude-opus-4-8"
/// "#).unwrap();
/// assert_eq!(l.default_provider, "anthropic");
/// assert!(l.api_key_env.is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LlmSection {
    pub default_provider: String,
    pub default_model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
}

/// A single entry in `[[registry]]` — an organization-root URL plus the
/// naming convention that maps pkgrefs to per-package repos under it,
/// plus the authentication regime to use when fetching from it.
///
/// ```
/// use vibe_core::manifest::{RegistrySection, NamingConvention, AuthKind};
///
/// let r: RegistrySection = toml::from_str(r#"
///     name = "vibespecs"
///     url = "https://github.com/vibespecs"
/// "#).unwrap();
/// assert_eq!(r.name, "vibespecs");
/// assert_eq!(r.naming, NamingConvention::Fqdn); // default convention
/// assert_eq!(r.auth, None);                     // omitted declaration
/// assert!(r.enabled);                           // on unless `enabled = false`
/// let explicit: RegistrySection = toml::from_str(
///     "name='restricted'\nurl='ssh://git@example.invalid/org'\nauth='none'\n",
/// ).unwrap();
/// assert_eq!(explicit.auth, Some(AuthKind::None));
/// assert!(toml::to_string(&explicit).unwrap().contains("auth = \"none\""));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "registry_spot::Raw", into = "registry_spot::Raw")]
pub struct RegistrySection {
    /// Present only for an explicitly declared Spot registry.
    pub spot: Option<crate::spot::SpotRegistryConfig>,
    /// Local alias — used in lockfile `registry` field and to target
    /// `[[mirror]]` / `[[override]]` entries at this registry.
    pub name: String,

    /// Backend family (PROP-002 `#registry-type`): `github`, `gitverse`,
    /// `git`, `monorepo` or `localdir`, case-insensitive on input and
    /// written lower-case. Absent means inferred from `url` — see
    /// [`RegistrySection::effective_type`].
    pub r#type: Option<RegistryType>,

    /// Organization-root URL. Generic git URL — any scheme `git` accepts
    /// (`git@host:…`, `ssh://…`, `https://…`, `file://…`).
    pub url: String,

    /// Registry-level ref. Reserved for a future registry-level metadata
    /// branch (capability index, trust policy); not consumed by install
    /// today. Defaults to `main`.
    pub r#ref: String,

    /// Convention mapping a `<kind>:<name>` pkgref to a package repo name
    /// under `url`.
    pub naming: NamingConvention,

    /// Authentication declaration, preserving omission separately from an
    /// explicit `none` restriction. Transport-aware resolution belongs to the
    /// composition owner; parsing does not infer credentials from the URL.
    /// `Some(AuthKind::None)` always serializes as `auth = "none"`.
    pub auth: Option<AuthKind>,

    /// Override env-var name for `auth = "token-env"`. Default
    /// (when omitted) is derived from the registry host —
    /// `VIBEVM_REGISTRY_TOKEN_<HOST_UPPER>` with dots and hyphens
    /// converted to underscores.
    pub token_env: Option<String>,

    /// Whether this registry participates in resolution. Default `true`;
    /// set `enabled = false` to switch a registry off temporarily without
    /// deleting its entry (PROP-002 §2.2.3 `#enabled`). A disabled registry
    /// is skipped by every resolution path (install / outdated / search /
    /// sync) and re-enabled by flipping the flag back — no re-add needed.
    pub enabled: bool,

    /// Location of this registry's index (PROP-005 §2.2
    /// `#form-factor`). Unset means the default `<registry-url>/index`;
    /// the exact value `"none"` switches index lookup off for this
    /// registry; the env override `VIBEVM_INDEX_URL_<REGISTRY>` wins
    /// over this key (an operator's per-run re-point beats a project
    /// property). The resolution ladder lives in
    /// `vibe_registry::index_client::resolve_index_url`.
    pub index_url: Option<String>,
}

// Missing fields use serde's default; a present value must be an AuthKind.
// In particular, explicit JSON null must not become an omitted declaration.
fn declared_registry_auth<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<AuthKind>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    AuthKind::deserialize(deserializer).map(Some)
}

/// Authentication regime per `[[registry]]`. See PROP-002 §2.2.1 for
/// the full semantics matrix; this enum is the schema-level encoding.
///
/// ```
/// use vibe_core::manifest::AuthKind;
///
/// assert!(AuthKind::default().is_default()); // `none` — public read
/// assert_eq!(AuthKind::TokenEnv.as_str(), "token-env");
/// // The wire form is this kebab name on a `[[registry]].auth` field.
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthKind {
    /// Public read-only. No credentials sent. In non-TTY / `--unattended`
    /// runs, credential helpers and terminal prompts are silenced so a
    /// 401 / 403 response classifies as `UnknownPackage` and the walk
    /// continues to the next registry. Default.
    #[default]
    #[serde(rename = "none")]
    None,
    /// Token from env-var (default name derived from host, override via
    /// `token_env`). Token is injected into the URL as
    /// `https://x-access-token:<TOKEN>@host/...` for the duration of
    /// each git invocation; never logged, never written to lockfile.
    #[serde(rename = "token-env")]
    TokenEnv,
    /// Opt-in: respect the system git `credential.helper` / `core.askPass`.
    /// On an interactive TTY without `--unattended` a GUI prompt (GCM,
    /// keychain, etc.) may appear; in scripted runs this collapses to
    /// the same behaviour as `None`.
    #[serde(rename = "credential-helper")]
    CredentialHelper,
    /// SSH-based fetch — URL must be ssh-form (`git@host:org`,
    /// `ssh://...`). Authentication delegated to ssh-agent / system
    /// keys; vibe does not touch ssh config.
    #[serde(rename = "ssh")]
    Ssh,
}

impl AuthKind {
    pub fn is_default(&self) -> bool {
        matches!(self, AuthKind::None)
    }

    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#AUTH-REGIMES"
    )]
    pub fn as_str(self) -> &'static str {
        match self {
            AuthKind::None => "none",
            AuthKind::TokenEnv => "token-env",
            AuthKind::CredentialHelper => "credential-helper",
            AuthKind::Ssh => "ssh",
        }
    }
}

impl RegistrySection {
    /// Resolve the env-var name vibe should consult for the token under
    /// `auth = "token-env"`. Per PROP-002 §2.2.1: explicit `token_env`
    /// wins; otherwise the name is derived from the registry's host —
    /// `VIBEVM_REGISTRY_TOKEN_<HOST_UPPER>` with `.` and `-` mapped to
    /// `_`. Returns `None` when the URL has no parseable host.
    pub fn resolve_token_env_name(&self) -> Option<String> {
        registry_token_env_name(&self.url, self.token_env.as_deref())
    }
}

/// Derive only an environment variable NAME for the actual selected source.
/// ```
/// assert_eq!(vibe_core::manifest::registry_token_env_name("https://example.invalid/org", None).as_deref(), Some("VIBEVM_REGISTRY_TOKEN_EXAMPLE_INVALID"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#TOKEN-ENV-DEFAULTING"
)]
pub fn registry_token_env_name(source: &str, explicit: Option<&str>) -> Option<String> {
    if let Some(explicit) = explicit {
        return Some(explicit.to_owned());
    }
    let host = registry_host(source)?;
    let mut sanitised = String::with_capacity(host.len());
    for ch in host.chars() {
        match ch {
            '.' | '-' => sanitised.push('_'),
            other if other.is_ascii_alphanumeric() || other == '_' => {
                sanitised.push(other.to_ascii_uppercase());
            }
            _ => return None,
        }
    }
    Some(format!("VIBEVM_REGISTRY_TOKEN_{sanitised}"))
}

/// Best-effort host extraction from a registry URL. Handles both
/// `https://host/path` / `ssh://host/path` (URL-shape) and
/// `git@host:path` (scp-shape). Returns `None` for shapes we can't
/// extract a host from (e.g. `file://`).
pub(crate) fn registry_host(url: &str) -> Option<&str> {
    for prefix in ["https://", "http://", "ssh://", "git+ssh://"] {
        if let Some(rest) = url.strip_prefix(prefix) {
            return rest.split('/').next()?.split('@').next_back();
        }
    }
    // scp-shape: git@host:path
    if let Some(at_idx) = url.find('@')
        && let Some(colon_idx) = url[at_idx..].find(':')
    {
        let host_start = at_idx + 1;
        let host_end = at_idx + colon_idx;
        if host_end > host_start {
            return Some(&url[host_start..host_end]);
        }
    }
    None
}

/// Convention for mapping a pkgref to a package repository name under a
/// registry's organization URL. The convention is a property of the
/// registry, not a global rule.
///
/// ```
/// use vibe_core::manifest::NamingConvention;
/// use vibe_core::Group;
///
/// let org = Group::parse("org.vibevm").unwrap();
/// // FQDN (the default) maps a (group, name) to a flat repo name.
/// assert_eq!(
///     NamingConvention::Fqdn.repo_name(None, &org, "wal").unwrap(),
///     "org.vibevm.wal",
/// );
/// assert!(NamingConvention::default().is_default());
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NamingConvention {
    /// `org.vibevm/wal` → `<org>/org.vibevm.wal`. The reverse-FQDN
    /// convention (PROP-008 §2.5, owner ruling 2026-08-13): a flat
    /// `<group>.<name>` repo name obeying real domain rules. The name is
    /// a single dot-free LDH label and the group carries no `_`, so the
    /// last dot splits the coordinate deterministically where `/` cannot
    /// be used; collision-free because `(group, name)` is unique. Default
    /// — the convention every group-aware registry uses.
    #[default]
    #[serde(rename = "fqdn")]
    Fqdn,
    /// `flow:wal` → `<org>/flow-wal`. A pre-`group` convention, kept for
    /// registries that have not adopted reverse-FQDN naming (PROP-008 §2.5).
    #[serde(rename = "kind-name")]
    KindName,
    /// `flow:wal` → `<org>/wal`. Legal only when names are globally unique
    /// across kinds within a registry.
    #[serde(rename = "name")]
    Name,
    /// `flow:wal` → `<org>/flow/wal`. Requires host support for nested
    /// repository paths (GitLab groups, Gitea orgs).
    #[serde(rename = "kind/name")]
    KindSlashName,
}

impl NamingConvention {
    pub fn is_default(&self) -> bool {
        matches!(self, NamingConvention::Fqdn)
    }

    /// Compute the repository name for a `(kind, group, name)` package
    /// under this convention.
    ///
    /// `Fqdn` uses `group` and is infallible — every group-native registry
    /// uses it. The legacy `kind-*` conventions use `kind`, which a kindless
    /// pkgref does not carry; calling them with `kind = None` is an error.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#REG-FIELD-NAMING"
    )]
    pub fn repo_name(
        &self,
        kind: Option<crate::package_ref::PackageKind>,
        group: &crate::package_ref::Group,
        name: &str,
    ) -> Result<String> {
        match self {
            NamingConvention::Fqdn => Ok(format!("{group}.{name}")),
            NamingConvention::KindName => {
                let kind = kind.ok_or_else(|| Error::BadPackageRef {
                    input: format!("{group}/{name}"),
                    reason: "the `kind-name` naming convention needs a kind".into(),
                })?;
                Ok(format!("{}-{name}", kind.as_str()))
            }
            NamingConvention::Name => Ok(name.to_string()),
            NamingConvention::KindSlashName => {
                let kind = kind.ok_or_else(|| Error::BadPackageRef {
                    input: format!("{group}/{name}"),
                    reason: "the `kind/name` naming convention needs a kind".into(),
                })?;
                Ok(format!("{}/{name}", kind.as_str()))
            }
        }
    }
}

/// A `[[mirror]]` entry: transparent alternative URL for a specific
/// registry (or `*` for any).
///
/// ```
/// use vibe_core::manifest::MirrorSection;
///
/// let m: MirrorSection = toml::from_str(r#"
///     of = "vibespecs"
///     url = "https://mirror.example/vibespecs"
/// "#).unwrap();
/// assert_eq!(m.of, "vibespecs");
/// assert_eq!(m.priority, 0); // default priority
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MirrorSection {
    /// Runtime declaration origin retained before merge/order; never a TOML key.
    #[serde(skip)]
    pub publication: crate::RoutePublication,
    /// Target registry name (matches a `[[registry]].name`) or `"*"` for
    /// any registry.
    pub of: String,
    /// Mirror URL. Any git URL.
    pub url: String,
    /// Priority within the target registry's mirror chain — lower = tried
    /// first. Default 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub priority: i32,
}

/// A `[[override]]` entry: direct source pin for a specific pkgref.
///
/// ```
/// use vibe_core::manifest::OverrideSection;
///
/// let o: OverrideSection = toml::from_str(r#"
///     pkgref = "feat:wal"
///     source_url = "https://github.com/me/feat-wal"
///     reason = "pinning a patched fork"
/// "#).unwrap();
/// assert_eq!(o.pkgref, "feat:wal");
/// assert_eq!(o.reason.as_deref(), Some("pinning a patched fork"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverrideSection {
    /// `<kind>:<name>` — the override applies to whatever version the
    /// pinned source / ref resolves to. Version constraints belong on the
    /// source, not here.
    pub pkgref: String,
    /// Source URL (any git URL or `file://`).
    pub source_url: String,
    /// Optional explicit ref — tag, branch, or commit. Defaults to `HEAD`
    /// on the source's default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<String>,
    /// Human-readable reason — surfaces in `vibe list --overrides`. Empty
    /// is legal but discouraged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

// ---------------------------------------------------------------------------
// Defaults and helpers
// ---------------------------------------------------------------------------

/// Default registry URL written into every new project's `vibe.toml` by
/// `vibe init` unless the operator overrides it.
///
/// **Org root, not a per-package URL.** Per-package URLs are derived at
/// fetch time via the registry's `naming` convention (default
/// `kind-name` produces `<org>/<kind>-<name>`).
///
/// **Host: GitHub.** The `vibespecs` registry organization moved from
/// GitVerse to GitHub on 2026-04-29 because GitVerse's public REST API
/// does not expose org-scoped repo creation, blocking
/// `vibe registry publish` end-to-end automation. Migration rationale:
/// [PROP-000 §7](../../../vibevm/vibespecs/common/PROP-000.xml#registry) and
/// [PROP-002 §2.10](../../../vibevm/vibespecs/modules/vibe-registry/PROP-002-decentralized-registry.xml#publish).
/// The vibevm tool source itself stays on GitVerse.
pub const DEFAULT_REGISTRY_URL: &str = "https://github.com/vibespecs";

/// Default name for the primary registry written by `vibe init` into new
/// projects. Matches the `name` field callers see in `vibe.toml`.
pub const DEFAULT_REGISTRY_NAME: &str = "vibespecs";

/// Default ref on the registry URL — `main`.
pub const DEFAULT_REGISTRY_REF: &str = "main";

/// Secondary `[[registry]]` written by `vibe init` alongside the GitHub
/// primary. Different organisation, different package set: GitHub remains
/// canonical for `vibe registry publish` automation; GitVerse is queried
/// on resolve fall-through so consumers can install packages that only
/// live on GitVerse without manual setup.
pub const DEFAULT_REGISTRY_GITVERSE_URL: &str = "https://gitverse.ru/vibespecs";

/// Default name for the secondary GitVerse registry written by `vibe init`.
pub const DEFAULT_REGISTRY_GITVERSE_NAME: &str = "vibespecs-gitverse";

pub(crate) fn default_ref() -> String {
    DEFAULT_REGISTRY_REF.to_string()
}

pub(crate) fn is_default_ref(r: &String) -> bool {
    r == DEFAULT_REGISTRY_REF
}

fn is_zero(x: &i32) -> bool {
    *x == 0
}

/// serde `default` for `RegistrySection::enabled` — a registry is on unless
/// explicitly switched off.
fn default_true() -> bool {
    true
}

/// serde `skip_serializing_if` for `enabled` — keep the common `true` case
/// out of a written `vibe.toml`, so only an explicit `enabled = false` shows.
fn is_true(b: &bool) -> bool {
    *b
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;
