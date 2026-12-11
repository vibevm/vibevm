specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-050#model");

use specmark::spec;
use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::manifest::artifact::ArtifactsWire;
use crate::manifest::compile::CompileSection;
use crate::manifest::deploy::DeploySectionWire;
use crate::manifest::document::{BootSection, Manifest, OriginSection, WorkspaceSection};
use crate::manifest::extension::{
    ExtensionDeclWire, ExtensionsControlWire, validate_extension_declarations,
};
use crate::manifest::i18n::I18nDecl;
use crate::manifest::mechanism::{MechanismDeclWire, MechanismRoutes, MechanismRoutesWire};
use crate::manifest::plane::validate_plane;
use crate::manifest::project::{
    ActiveSection, LlmSection, MirrorSection, OverrideSection, ProjectSection, RegistrySection,
};

use super::{
    BinaryDecl, BootSnippet, BootstrapDecl, Compatibility, ConditionalTarget, ConflictsList,
    DocumentationDecl, DocumentsDecl, EmbeddedSourceDecl, FeaturesTable, GlossaryDecl,
    McpServerDecl, MediaDecl, NavigationDecl, Obsoletes, PackageMeta, ProcessDecl, Provides,
    Recommends, Requires, RequiresAny, SkillDecl, Suggests, TranslatesDecl,
};

/// Per-edge seepage level: how far the target travels toward consumers.
///
/// ```
/// use std::collections::BTreeMap;
/// use vibe_core::manifest::AccessLevel;
///
/// let levels: BTreeMap<String, AccessLevel> =
///     toml::from_str("level = \"friends-only\"").unwrap();
/// assert_eq!(levels["level"], AccessLevel::FriendsOnly);
/// assert!(toml::to_string(&levels).unwrap().contains("friends-only"));
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccessLevel {
    /// The default: the target seeps to every consumer above.
    #[default]
    Public,
    /// The edge is traversed only in the declaring node's dev world.
    Private,
    /// The target seeps only to consumers that befriend the declarant.
    FriendsOnly,
}

/// The role-blind `[visibility]` section.
///
/// ```
/// use vibe_core::manifest::VisibilityMeta;
///
/// let meta: VisibilityMeta = toml::from_str("allow-friends = []").unwrap();
/// assert_eq!(meta.allow_friends, Some(Vec::new()));
/// assert!(!meta.is_empty());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct VisibilityMeta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub friends: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unfriend: Vec<String>,
    /// Absent is open, an empty list is sealed, and a list names the circle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_friends: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignore_concept_warnings: Vec<String>,
}

impl VisibilityMeta {
    /// Whether the section carries no declaration.
    ///
    /// ```
    /// use vibe_core::manifest::VisibilityMeta;
    ///
    /// assert!(VisibilityMeta::default().is_empty());
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-050#VISIBILITY-SECTION")]
    pub fn is_empty(&self) -> bool {
        self.friends.is_empty()
            && self.unfriend.is_empty()
            && self.allow_friends.is_none()
            && self.ignore_concept_warnings.is_empty()
    }
}

/// One `[override]` entry: the sanctioned path-scoped break-in.
///
/// ```
/// use vibe_core::manifest::{AccessLevel, OverrideEntry};
///
/// let entry: OverrideEntry = toml::from_str("access = \"private\"").unwrap();
/// assert_eq!(entry.access, Some(AccessLevel::Private));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct OverrideEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<AccessLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend: Option<bool>,
    /// `true` kills the targeted edge on chains through the declarant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude: Option<bool>,
    /// A node-targeted replacement for its sealed-circle declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_friends: Option<AllowFriendsOverride>,
}

/// `allow-friends = "*"` or a replacement permits list.
///
/// ```
/// use vibe_core::manifest::{AllowFriendsOverride, OverrideEntry};
///
/// let entry: OverrideEntry = toml::from_str("allow-friends = \"*\"").unwrap();
/// assert_eq!(entry.allow_friends, Some(AllowFriendsOverride::Everyone("*".into())));
/// assert!(toml::from_str::<OverrideEntry>("allow-friends = \"somebody\"").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum AllowFriendsOverride {
    Everyone(String),
    List(Vec<String>),
}

impl<'de> Deserialize<'de> for AllowFriendsOverride {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Wire {
            Everyone(String),
            List(Vec<String>),
        }

        match Wire::deserialize(deserializer)? {
            Wire::Everyone(value) if value == "*" => Ok(Self::Everyone(value)),
            Wire::Everyone(value) => Err(serde::de::Error::custom(format!(
                "allow-friends string must be `*`, got `{value}`"
            ))),
            Wire::List(values) => Ok(Self::List(values)),
        }
    }
}

/// The `[override]` table keyed by an edge or node coordinate.
///
/// ```
/// use vibe_core::manifest::{OverrideTable, OverrideTarget};
///
/// let table: OverrideTable = toml::from_str(
///     "\"org.x/a -> org.x/b\" = { access = \"public\" }",
/// ).unwrap();
/// assert!(matches!(table.targets().unwrap()[0].0, OverrideTarget::Edge { .. }));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OverrideTable(pub BTreeMap<String, OverrideEntry>);

/// A validated `[override]` key.
///
/// ```
/// use vibe_core::manifest::OverrideTarget;
///
/// let target = OverrideTarget::Node("org.x/api".into());
/// assert!(matches!(target, OverrideTarget::Node(_)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverrideTarget {
    Edge { from: String, to: String },
    Node(String),
}

impl OverrideTable {
    /// Parse and validate every key and its edge/node field combination.
    ///
    /// ```
    /// use vibe_core::manifest::OverrideTable;
    ///
    /// let table: OverrideTable = toml::from_str(
    ///     "\"org.x/api\" = { allow-friends = \"*\" }",
    /// ).unwrap();
    /// assert_eq!(table.targets().unwrap().len(), 1);
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-050#OVERRIDE-ANYWHERE")]
    pub fn targets(&self) -> Result<Vec<(OverrideTarget, &OverrideEntry)>, String> {
        self.0
            .iter()
            .map(|(key, entry)| {
                let target = parse_override_target(key)?;
                match &target {
                    OverrideTarget::Node(_) if edge_fields_present(entry) => Err(format!(
                        "override node `{key}` may set only `allow-friends`"
                    )),
                    OverrideTarget::Edge { .. } if entry.allow_friends.is_some() => Err(format!(
                        "override edge `{key}` cannot set node field `allow-friends`"
                    )),
                    _ => {
                        validate_allow_friends(entry)?;
                        Ok((target, entry))
                    }
                }
            })
            .collect()
    }
}

fn parse_override_target(key: &str) -> Result<OverrideTarget, String> {
    let pieces: Vec<&str> = key.split("->").collect();
    match pieces.as_slice() {
        [node] => {
            let node = node.trim();
            validate_coordinate(node, key)?;
            Ok(OverrideTarget::Node(node.to_string()))
        }
        [from, to] => {
            let from = from.trim();
            let to = to.trim();
            validate_coordinate(from, key)?;
            validate_coordinate(to, key)?;
            Ok(OverrideTarget::Edge {
                from: from.to_string(),
                to: to.to_string(),
            })
        }
        _ => Err(format!("invalid override key `{key}`: expected one `->`")),
    }
}

fn validate_coordinate(coordinate: &str, key: &str) -> Result<(), String> {
    if coordinate_is_valid(coordinate) {
        Ok(())
    } else {
        Err(format!(
            "invalid override key `{key}`: `{coordinate}` is not a `<group>/<name>` coordinate"
        ))
    }
}

fn coordinate_is_valid(coordinate: &str) -> bool {
    !coordinate.chars().any(char::is_whitespace)
        && coordinate.split_once('/').is_some_and(|(group, name)| {
            !group.is_empty() && !name.is_empty() && !name.contains('/')
        })
}

fn edge_fields_present(entry: &OverrideEntry) -> bool {
    entry.access.is_some() || entry.friend.is_some() || entry.exclude.is_some()
}

fn validate_allow_friends(entry: &OverrideEntry) -> Result<(), String> {
    match &entry.allow_friends {
        Some(AllowFriendsOverride::Everyone(value)) if value != "*" => {
            Err(format!("allow-friends string must be `*`, got `{value}`"))
        }
        _ => Ok(()),
    }
}

pub(crate) fn visibility_is_empty(value: &Option<VisibilityMeta>) -> bool {
    value.as_ref().is_none_or(VisibilityMeta::is_empty)
}

pub(crate) fn validate_visibility(meta: &VisibilityMeta) -> Result<(), String> {
    for (field, values) in [("friends", &meta.friends), ("unfriend", &meta.unfriend)] {
        for value in values {
            if !coordinate_is_valid(value) {
                return Err(format!("invalid visibility.{field} coordinate `{value}`"));
            }
        }
    }
    if let Some(circle) = &meta.allow_friends {
        for value in circle {
            if let Some(group) = value.strip_suffix("/*") {
                if group.is_empty() || group.contains('/') || group.chars().any(char::is_whitespace)
                {
                    return Err(format!("invalid allow-friends pattern `{value}`"));
                }
            } else if !coordinate_is_valid(value) {
                return Err(format!("invalid allow-friends coordinate `{value}`"));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum OverrideWire {
    Registry(Vec<OverrideSection>),
    Visibility(OverrideTable),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ManifestWire {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    repository: Vec<crate::manifest::RepoEntryDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    package_provider: Vec<crate::manifest::PackageProviderDecl>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    project: Option<ProjectSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    package: Option<PackageMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    template: Option<crate::manifest::TemplateSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    system_prompt: Option<crate::manifest::SystemPromptSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layers: Option<crate::manifest::LayersSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    application: Option<crate::manifest::ApplicationDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    installer_options: Vec<crate::manifest::InstallerOptionDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    workspace: Option<WorkspaceSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<OriginSection>,
    #[serde(default, skip_serializing_if = "Requires::is_empty")]
    requires: Requires,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    requires_any: Vec<RequiresAny>,
    #[serde(default, skip_serializing_if = "Provides::is_empty")]
    provides: Provides,
    #[serde(default, skip_serializing_if = "Obsoletes::is_empty")]
    obsoletes: Obsoletes,
    #[serde(default, skip_serializing_if = "ConflictsList::is_empty")]
    conflicts: ConflictsList,
    #[serde(default, skip_serializing_if = "Recommends::is_empty")]
    recommends: Recommends,
    #[serde(default, skip_serializing_if = "Suggests::is_empty")]
    suggests: Suggests,
    #[serde(
        default,
        rename = "embedded_source",
        skip_serializing_if = "Vec::is_empty"
    )]
    embedded_sources: Vec<EmbeddedSourceDecl>,
    #[serde(default, rename = "skill", skip_serializing_if = "Vec::is_empty")]
    skills: Vec<SkillDecl>,
    #[serde(default, rename = "process", skip_serializing_if = "Vec::is_empty")]
    processes: Vec<ProcessDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bootstrap: Option<BootstrapDecl>,
    #[serde(default, rename = "binary", skip_serializing_if = "Vec::is_empty")]
    binaries: Vec<BinaryDecl>,
    #[serde(default, rename = "mcp_server", skip_serializing_if = "Vec::is_empty")]
    mcp_servers: Vec<McpServerDecl>,
    #[serde(default, rename = "documents", skip_serializing_if = "Vec::is_empty")]
    documents: Vec<DocumentsDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    documentation: Option<DocumentationDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    translates: Option<TranslatesDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    media: Option<MediaDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    navigation: Option<NavigationDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    glossary: Option<GlossaryDecl>,
    /// `[translations]` — **refused, and read only so the refusal can
    /// say why.** A source stores no list of its translations: which
    /// adaptations a manual has is computed from the `translates`
    /// edges at every render, exactly as officiality is computed from
    /// `documents` and `documentation`. A stored list would be a
    /// second source of truth that goes stale the moment someone
    /// publishes a translation (PROP-057 `##LOC-NO-TRANSLATIONS-TABLE`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    translations: Option<toml::Value>,
    /// `[hooks]` — **retired, and read only so the refusal can name the
    /// replacement.** Install-time scripts are explicit `[[extension]]`
    /// contributions at `slot:pre-install` / `slot:post-install`; without
    /// this reader the table would be refused as an anonymous unknown key
    /// (PROP-020 `#LEGACY-HOOKS-REMOVED`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hooks: Option<toml::Value>,
    #[serde(default, rename = "extension", skip_serializing_if = "Vec::is_empty")]
    extensions: Vec<ExtensionDeclWire>,
    #[serde(default, rename = "command", skip_serializing_if = "Vec::is_empty")]
    run_commands: Vec<crate::manifest::RunCommandDecl>,
    #[serde(
        default,
        rename = "extensions",
        skip_serializing_if = "ExtensionsControlWire::is_empty"
    )]
    extension_controls: ExtensionsControlWire,
    #[serde(default, rename = "mechanism", skip_serializing_if = "Vec::is_empty")]
    mechanisms: Vec<MechanismDeclWire>,
    #[serde(
        default,
        rename = "mechanisms",
        skip_serializing_if = "MechanismRoutesWire::is_empty"
    )]
    mechanism_routes: MechanismRoutesWire,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artifacts: Option<ArtifactsWire>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deploy: Option<DeploySectionWire>,
    #[serde(default, skip_serializing_if = "crate::remap::RemapSection::is_empty")]
    remap: crate::remap::RemapSection,
    #[serde(
        default,
        skip_serializing_if = "crate::remap::PolicySection::is_default"
    )]
    policy: crate::remap::PolicySection,
    #[serde(default, skip_serializing_if = "Compatibility::is_empty")]
    compatibility: Compatibility,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boot_snippet: Option<BootSnippet>,
    #[serde(default, skip_serializing_if = "FeaturesTable::is_empty")]
    features: FeaturesTable,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    configuration: Option<crate::manifest::ConfigurationDecl>,
    #[serde(default, rename = "target", skip_serializing_if = "BTreeMap::is_empty")]
    conditional_deps: BTreeMap<String, ConditionalTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active: Option<ActiveSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    llm: Option<LlmSection>,
    #[serde(default, rename = "registry", skip_serializing_if = "Vec::is_empty")]
    registries: Vec<RegistrySection>,
    #[serde(
        default,
        skip_serializing_if = "crate::manifest::SourcePolicyDecl::is_empty"
    )]
    source_policy: crate::manifest::SourcePolicyDecl,
    #[serde(default, rename = "mirror", skip_serializing_if = "Vec::is_empty")]
    mirrors: Vec<MirrorSection>,
    #[serde(default, rename = "override", skip_serializing_if = "Option::is_none")]
    override_wire: Option<OverrideWire>,
    #[serde(default, skip_serializing_if = "visibility_is_empty")]
    visibility: Option<VisibilityMeta>,
    #[serde(default, skip_serializing_if = "I18nDecl::is_default")]
    i18n: I18nDecl,
    #[serde(default, skip_serializing_if = "BootSection::is_empty")]
    boot: BootSection,
    #[serde(default, skip_serializing_if = "CompileSection::is_default")]
    compile: CompileSection,
    #[serde(
        default,
        skip_serializing_if = "crate::manifest::LinkingConfig::is_empty"
    )]
    linking: crate::manifest::LinkingConfig,
    #[serde(
        default,
        skip_serializing_if = "crate::manifest::InstallPolicyConfig::is_empty"
    )]
    install: crate::manifest::InstallPolicyConfig,
}

impl ManifestWire {
    pub(crate) fn is_repo(&self) -> bool {
        self.package.as_ref().is_some_and(|p| p.kind.is_repo())
    }
}

mod conversion;
