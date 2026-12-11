specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");

use super::*;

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
