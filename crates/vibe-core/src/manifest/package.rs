//! Package-role sections of a `vibe.toml` manifest.
//!
//! A node whose `vibe.toml` carries a `[package]` table is a **publishable
//! artifact**. The types in this module are the building blocks of that role —
//! identity (`[package]`), declared writes, the capability vocabulary
//! (`[provides]` / `[requires]` / `[[requires_any]]` / `[obsoletes]` /
//! `[conflicts]`), `[features]`, and conditional dependencies. They are
//! assembled into the unified [`Manifest`](super::Manifest) document; this
//! module owns no file I/O.
//!
//! Schema: `VIBEVM-SPEC.md` §7.3. The capability-based dependency vocabulary
//! (`[provides]` / `[requires]` / `[[requires_any]]` / `[obsoletes]` /
//! `[conflicts]`) is defined in [PROP-002 §2.9](../../../vibevm/vibespecs/modules/vibe-registry/PROP-002-decentralized-registry.xml#capability).
//!
//! `[requires.packages]` is a TOML table — each key a bare `<kind>:<name>`
//! pkgref, each value either a version-constraint string (registry-resolved)
//! or an inline-table (registry-resolved with options, or a git-source
//! declaration per PROP-002 §2.4.1). There is no legacy array form. An
//! inline-table value may also carry a `link` field — the dependency's
//! inclusion type (PROP-009 §2.4).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#git-source");

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use specmark::spec;

use crate::error::Result;
#[cfg(test)]
use crate::package_ref::Group;
use crate::package_ref::{PackageKind, PackageRef, VersionSpec};

pub(crate) mod application;
mod binary;
mod bootstrap;
mod configuration_intent;
mod deps;
mod documentation;
mod embedded_source;
mod features;
mod mcp_server;
mod meta;
mod process;
mod skill;
mod source_export;
mod system_prompt;
mod template;
mod weak_deps;
mod when;
mod wire;

pub use application::ApplicationDecl;
pub use binary::BinaryDecl;
pub use bootstrap::{BootstrapDecl, BootstrapFile};
pub use deps::{GitPackageDep, GitRefKind, PathPackageDep, VarRegistryDep};
pub use documentation::{
    ABSTRACT_LIMIT, DocumentationDecl, DocumentsDecl, GlossaryDecl, MediaDecl,
    NavigationChapterDecl, NavigationDecl, NavigationSectionDecl, TranslatesDecl,
};
pub(crate) use documentation::{
    chapter_id_form_is_valid, coordinate_form_is_valid, media_path_is_inside_package,
    pinned_path_form_is_valid, section_id_form_is_valid, version_constraint_is_valid,
};
pub use embedded_source::{EmbeddedSourceAuth, EmbeddedSourceDecl, EmbeddedSourceKind};
pub use features::FeaturesTable;
pub use mcp_server::{MCP_ARG_VARS, McpServerDecl};
pub use meta::PackageMeta;
pub use process::{ProcessDecl, process_name_is_valid};
pub use skill::{SkillDecl, SkillResourceDecl};
pub use source_export::SourceExport;
pub use system_prompt::{
    AgyCarrierMode, AgyHarness, CODEX_DOC_MAX_BYTES_DEFAULT, ClaudeHarness, CodexHarness,
    DocMaxBytes, EntrypointChoice, EntrypointFile, HarnessDelivery, HarnessTable, HostChoice,
    LaneForm, NativeHarness, OpenCodeHarness, QwenHarness, SystemPromptSection, TargetSelection,
};
pub use template::{
    CHANNEL_NAME_RULE, ChannelRule, DigestSource, PrereleasePolicy, Scalar, TemplateSection, Ttl,
    VersionItem, VersionSource, channel_name_is_valid,
};
pub use weak_deps::{Recommends, Suggests};
pub use when::WhenCondition;

/// `skip_serializing_if` helper for boolean fields that default to `false`.
fn is_false(b: &bool) -> bool {
    !*b
}

/// `[package].format` — the PROP-035 §3 package format, selecting whether a
/// package is carried whole (`simple`) or participates through the spec
/// compiler's directives (`normal`).
///
/// The distinction is what the boot linker keys on: a `static`-linked `normal`
/// package is compiled to the tree-shaken, `#source`-merged closure reachable
/// from its contract (PROP-035 §8), where a `simple` one is concatenated
/// verbatim (the whole file, its over-load the author's problem, PROP-035 §3).
///
/// ```
/// use vibe_core::manifest::PackageFormat;
///
/// // Absent `format`, a package is `simple` — the fail-safe default
/// // (PROP-035 §3): a forgotten format over-loads (visibly working) rather
/// // than silently loading nothing.
/// assert_eq!(PackageFormat::default(), PackageFormat::Simple);
/// assert!(PackageFormat::default().is_default());
/// assert!(PackageFormat::Normal.is_normal());
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageFormat {
    /// Carried whole, directive-free — legacy / adapted prompts, and the
    /// fail-safe default (PROP-035 §3).
    #[default]
    Simple,
    /// The VibeVM-native form: the contract/source split and the directive
    /// compiler (`#embed` / `#use` / `#source`), so the package is tree-shaken
    /// and its `static` lane compiled to the closure, not concatenated whole.
    Normal,
}

impl PackageFormat {
    /// `true` for the default (`simple`) — lets the serializer skip the field
    /// on an unchanged manifest.
    pub fn is_default(&self) -> bool {
        matches!(self, PackageFormat::Simple)
    }

    /// `true` iff this is the `normal` format — the spec-compiler form the
    /// boot linker compiles rather than concatenates.
    pub fn is_normal(&self) -> bool {
        matches!(self, PackageFormat::Normal)
    }
}

/// `[package].authorship` — who wrote the prose a documentation package
/// carries (PROP-057 `##CARD-AUTHORSHIP`).
///
/// Metadata of the DOCUMENT and of nothing else. It says whose hand is in
/// the text a reader is about to read, so that a shelf can be filtered by
/// it; it is never an attribution of the commits or of the repository,
/// whose authorship law is PROP-000 `##commits`. The two questions only
/// look alike: a manual written by a model is still committed by the
/// person who reviewed and signed it.
///
/// Absent means unknown, which is the honest state of every package that
/// declares nothing — and the reason the field is an `Option` rather than
/// a defaulted value: `human` as a default would put an assertion in
/// every manifest that never made one.
///
/// ```
/// use vibe_core::manifest::{Authorship, PackageMeta};
///
/// let p: PackageMeta = toml::from_str(r#"
///     name = "manual"
///     group = "org.example"
///     kind = "doc"
///     version = "1.0.0"
///     authorship = "ai"
/// "#).unwrap();
/// assert_eq!(p.authorship, Some(Authorship::Ai));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Authorship {
    /// A person wrote the prose.
    Human,
    /// A model wrote the prose.
    Ai,
    /// Both hands are in the text.
    Mixed,
}

impl Authorship {
    /// The word a manifest spells.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-057#CARD-AUTHORSHIP")]
    pub fn as_str(self) -> &'static str {
        match self {
            Authorship::Human => "human",
            Authorship::Ai => "ai",
            Authorship::Mixed => "mixed",
        }
    }
}

impl PackageMeta {
    /// Produce a `PackageRef` pinning this package to its exact version.
    #[spec(implements = "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#package-identity")]
    pub fn as_package_ref(&self) -> Result<PackageRef> {
        // Structural `=` pin — `VersionReq::parse("={version}")` rejects
        // build metadata, which never participates in pinning anyway.
        let req = semver::VersionReq {
            comparators: vec![semver::Comparator {
                op: semver::Op::Exact,
                major: self.version.major,
                minor: Some(self.version.minor),
                patch: Some(self.version.patch),
                pre: self.version.pre.clone(),
            }],
        };
        PackageRef::new(
            Some(self.kind),
            Some(self.group.clone()),
            self.name.clone(),
            VersionSpec::Req(req),
        )
    }
}

/// `[package].publish` — whether and where `vibe workspace publish` ships a
/// node. PROP-007 §2.7. Cargo's `publish` shape: a bool or a registry list.
///
/// ```
/// use vibe_core::manifest::PublishPosture;
///
/// let everywhere = PublishPosture::default(); // `publish = true`
/// assert!(everywhere.is_default());
/// assert!(everywhere.includes("vibespecs"));
///
/// let only = PublishPosture::Registries(vec!["vibespecs".into()]);
/// assert!(only.includes("vibespecs"));
/// assert!(!only.includes("other"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PublishPosture {
    /// `publish = true` — published into every configured registry.
    /// `publish = false` — never published (workspace-internal).
    All(bool),
    /// `publish = ["vibespecs", ...]` — published only into these named
    /// registries.
    Registries(Vec<String>),
}

impl Default for PublishPosture {
    fn default() -> Self {
        PublishPosture::All(true)
    }
}

impl PublishPosture {
    /// `true` for the default posture (`publish = true`) — lets the
    /// serializer skip the field on unchanged manifests.
    pub fn is_default(&self) -> bool {
        matches!(self, PublishPosture::All(true))
    }

    /// `true` iff this node is never published (`publish = false`).
    pub fn is_never(&self) -> bool {
        matches!(self, PublishPosture::All(false))
    }

    /// `true` iff this node should be published into the registry with the
    /// given local name.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#PUBLISH-POSTURE"
    )]
    pub fn includes(&self, registry_name: &str) -> bool {
        match self {
            PublishPosture::All(all) => *all,
            PublishPosture::Registries(names) => names.iter().any(|n| n == registry_name),
        }
    }
}

/// `[package].materialization` — how a package's content is placed into its
/// `vibedeps/` slot (PROP-022 §2.1). Three modes along two axes of "big":
/// `hardlink` shares bytes for few-but-large files; `in-place` avoids any
/// per-file tree walk for repos with millions of files.
///
/// The default mode is named `copy` (owner ruling 2026-08-13; it was
/// `snapshot` before PROP-044 §2b reserved that word for the unfrozen
/// version). The legacy spelling is refused with the rename recipe, not
/// silently aliased — one idiom per operation.
///
/// ```
/// use vibe_core::manifest::Materialization;
///
/// // Default is the vendored full copy.
/// assert_eq!(Materialization::default(), Materialization::Copy);
/// assert!(Materialization::default().is_default());
///
/// // The wire form is kebab-case (`in-place`).
/// let m: Materialization = toml::from_str(r#"m = "in-place""#)
///     .map(|t: toml::value::Table| t["m"].clone().try_into().unwrap())
///     .unwrap();
/// assert_eq!(m, Materialization::InPlace);
/// assert!(!m.is_default());
///
/// // `in-place` identity is the git commit, not a content hash (PROP-022 §2.5).
/// assert!(Materialization::InPlace.is_in_place());
/// assert!(!Materialization::Copy.is_in_place());
/// ```
#[spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-022#modes",
    r = 1
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Materialization {
    /// The default: live-git cache → `.git`-stripped content tree → full
    /// copy into the slot. Identified by `content_hash`, vendored into the
    /// project's git (PROP-022 §2.2).
    #[default]
    Copy,
    /// Per-file hardlink from the cached content tree, copy on change, copy
    /// fallback on cross-volume / unsupported filesystems (PROP-022 §2.3).
    /// For packages big in bytes but modest in file count.
    Hardlink,
    /// Git-native, project-local clone landed directly in the slot, managed
    /// in place by git; identity is `resolved_commit`, not `content_hash`
    /// (PROP-022 §2.4/§2.5). For repos with millions of files.
    InPlace,
}

impl<'de> serde::Deserialize<'de> for Materialization {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        match s.as_str() {
            "copy" => Ok(Materialization::Copy),
            "hardlink" => Ok(Materialization::Hardlink),
            "in-place" => Ok(Materialization::InPlace),
            // The pre-2026-08-13 name. Refused with the recipe rather than
            // aliased: `snapshot` now names an unfrozen version (PROP-044
            // §2b), and a quiet alias would keep the collision alive.
            "snapshot" => Err(serde::de::Error::custom(
                "`materialization = \"snapshot\"` was renamed to `\"copy\"` \
                 (2026-08-13; `snapshot` now means an unfrozen version — \
                 spec://org.vibevm.core/vibevm/common/PROP-044#laws); \
                 fix: write `materialization = \"copy\"`",
            )),
            other => Err(serde::de::Error::custom(format!(
                "unknown materialization `{other}` — one of `copy`, \
                 `hardlink`, `in-place` \
                 (spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-022#modes)"
            ))),
        }
    }
}

impl Materialization {
    /// `true` for the default mode (`copy`) — lets the serializer skip
    /// the field on a manifest that does not set it.
    pub fn is_default(&self) -> bool {
        matches!(self, Materialization::Copy)
    }

    /// `true` iff this mode is `in-place` — the git-managed, commit-identified
    /// mode whose slot is not vendored and whose destructive operations are
    /// guarded (PROP-022 §2.4/§2.6/§2.7).
    pub fn is_in_place(&self) -> bool {
        matches!(self, Materialization::InPlace)
    }
}

/// `[compatibility]` — optional gates on the consuming toolchain: a minimum
/// `vibe` version and the package kinds this one needs present.
///
/// ```
/// use vibe_core::manifest::Compatibility;
///
/// let c: Compatibility = toml::from_str(r#"
///     min_vibe_version = "0.2"
///     requires_kinds = ["stack"]
/// "#).unwrap();
/// assert_eq!(c.min_vibe_version.as_deref(), Some("0.2"));
/// assert!(!c.is_empty());
/// assert!(Compatibility::default().is_empty());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compatibility {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_vibe_version: Option<String>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires_kinds: Vec<PackageKind>,
}

impl Compatibility {
    pub fn is_empty(&self) -> bool {
        self.min_vibe_version.is_none() && self.requires_kinds.is_empty()
    }
}

/// Inclusion type for a dependency's boot contribution — the point on the
/// static/dynamic-linking spectrum at which `vibe` resolves it (PROP-009
/// §2.4).
///
/// Set by the consumer on a `[requires.packages]` entry (`link = "…"`); a
/// package may suggest a default on its own `[boot_snippet]`; a workspace
/// may set a fallback in `[boot].default_link`. Absent everywhere, the
/// type is [`LinkType::Dynamic`].
///
/// ```
/// use vibe_core::manifest::LinkType;
///
/// // Absent everywhere, a dependency links dynamically (PROP-009 §2.4); a
/// // consumer overrides it per-dep with `link = "static"`.
/// assert_eq!(LinkType::default(), LinkType::Dynamic);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LinkType {
    /// Compiled into the generated `STATIC.md`, read first — the
    /// statically-linked priority lane (AOT). The **soft** default (PROP-038
    /// §2.3): a package linked `static` by more than one consumer is
    /// **hoisted** to the least common static-zone ancestor and linked once
    /// (compile-time dedup, PROP-038 §2.4), so the text is not duplicated.
    Static,
    /// The default. `vibe` resolves the contribution to a concrete path in
    /// the generated `INDEX.md`; the agent reads it **dynamically, on
    /// demand**. An optional `when` condition (PROP-009 §2.6) gates that
    /// read — context-gated / conditional loading.
    #[default]
    Dynamic,
    /// This package **and its entire transitive closure** are pulled
    /// `static` (PROP-035 §12 / PROP-034 §2.1). A consumer-side property of
    /// the edge — the same package can be pulled `static-transitive` by one
    /// consumer and `dynamic` by another. Resolved to `static` at emission,
    /// with the mode propagated across the closure by `bootgen`.
    #[serde(rename = "static-transitive")]
    StaticTransitive,
    /// `static-hard` (PROP-038 §2.3) — an explicit opt-out of soft hoisting.
    /// Compiled **locally** into every consumer's `STATIC.md`, never hoisted;
    /// duplicates are deduped at read time by the read-set (PROP-035 §7.4).
    /// For a package that must load only with its consumer — lazy locality
    /// chosen over compile-time dedup.
    #[serde(rename = "static-hard")]
    StaticHard,
}

/// Ordering band for a package's boot snippet within the computed boot
/// sequence (PROP-009 §2.5). Replaces the author-chosen `NN-` numeric
/// prefix, which cannot survive a workspace's combined namespace.
///
/// `vibe` composes the sequence `foundation` → the node's own boot →
/// dependency boot → `user-override`.
///
/// ```
/// use vibe_core::manifest::BootCategory;
///
/// // The categories a boot snippet can declare; the wire form is the
/// // kebab-case name (e.g. `category = "user-override"`), shown on
/// // `BootSnippet` below. `flow` / `stack` / `tool` / `app` are package
/// // contributions and sort into the dependency band.
/// let categories = [
///     BootCategory::Foundation,
///     BootCategory::Flow,
///     BootCategory::Stack,
///     BootCategory::Tool,
///     BootCategory::App,
///     BootCategory::UserOverride,
/// ];
/// assert_eq!(categories.len(), 6);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BootCategory {
    /// Project-wide foundation — conventions, the four rules, technology
    /// choices. Composed first.
    Foundation,
    /// A `flow` package's discipline contribution.
    Flow,
    /// A `stack` package's technology contribution.
    Stack,
    /// A `tool` package's contribution — an installed tool's boot snippet.
    Tool,
    /// An `app` package's contribution.
    App,
    /// User-owned overrides — composed last, so they win.
    UserOverride,
}

/// An operating system a [`WhenCondition::Os`] gate can name. The values
/// match Rust's `std::env::consts::OS`.
///
/// ```
/// use vibe_core::manifest::TargetOs;
///
/// assert_eq!(TargetOs::Linux.as_str(), "linux");
/// assert_eq!(TargetOs::Windows.to_string(), "windows");
/// let _ = TargetOs::current();
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetOs {
    /// Microsoft Windows — `std::env::consts::OS == "windows"`.
    Windows,
    /// Linux — `std::env::consts::OS == "linux"`.
    Linux,
    /// Apple macOS — `std::env::consts::OS == "macos"`.
    Macos,
}

impl TargetOs {
    /// The canonical lowercase name — a `std::env::consts::OS` value.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-009#SCHEMA-BOOT-SNIPPET"
    )]
    pub fn as_str(self) -> &'static str {
        match self {
            TargetOs::Windows => "windows",
            TargetOs::Macos => "macos",
            TargetOs::Linux => "linux",
        }
    }

    /// The operating system this process runs on, when vibevm recognises
    /// it — `None` on a platform outside the supported set.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-009#SCHEMA-BOOT-SNIPPET"
    )]
    pub fn current() -> Option<Self> {
        match std::env::consts::OS {
            "windows" => Some(TargetOs::Windows),
            "macos" => Some(TargetOs::Macos),
            "linux" => Some(TargetOs::Linux),
            _ => None,
        }
    }
}

impl std::fmt::Display for TargetOs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `[boot_snippet]` — the boot contribution a package ships (package-role).
///
/// ```
/// use vibe_core::manifest::BootSnippet;
/// let b: BootSnippet = toml::from_str(r#"
///     source = "boot/10-flow-wal.md"
///     concepts = ["WAL", "spec/WAL.md"]
///
///     [[fragment]]
///     source = "boot/11-flow-wal-extra.md"
///     when = "installed:org.vibevm.world/redbook"
/// "#).unwrap();
/// assert_eq!(b.source.to_str(), Some("boot/10-flow-wal.md"));
/// assert_eq!(b.concepts, ["WAL", "spec/WAL.md"]);
/// assert_eq!(b.fragments.len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootSnippet {
    /// Path to the source file inside the package directory, e.g.
    /// `boot/10-flow-wal.md`.
    pub source: PathBuf,
    /// Ordering category for the computed boot sequence (PROP-009 §2.5).
    /// Absent on pre-PROP-009 manifests; the computed-view engine derives
    /// a fallback from the package kind when this is `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<BootCategory>,
    /// Suggested default inclusion type (PROP-009 §2.4). Only a hint — the
    /// consumer's own `link` declaration always wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<LinkType>,
    /// Activation condition: `os:*` remains a dynamic INDEX predicate;
    /// `installed:*` is resolved while artifacts are generated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<WhenCondition>,
    /// Additional independently conditional contributions from this package.
    #[serde(default, skip_serializing_if = "Vec::is_empty", rename = "fragment")]
    pub fragments: Vec<BootSnippetFragment>,
    /// Tokens that identify this package's discipline (PROP-049 §4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub concepts: Vec<String>,
}

mod fragment;
pub use fragment::BootSnippetFragment;

mod visibility;
pub(crate) use visibility::{ManifestWire, validate_visibility};
mod capabilities;
pub use capabilities::*;

#[cfg(test)]
#[path = "package/tests.rs"]
mod tests;

pub(in crate::manifest) use wire::parse_pkgref_key;
