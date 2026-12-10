//! Authored source interpretation, selected before any parser sees bytes.
//!
//! This is a pure manifest declaration and selector. It neither reads source
//! content nor grants trust to an authored statement.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-DESCRIPTOR-GRAMMAR");

use specmark::spec;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Manifest, PackageMeta, declarant_path};
use crate::layout;

pub(crate) mod anchor;
pub use anchor::SourceAnchor;
mod mount;
pub use mount::{
    MountNameError, RESERVED_MOUNT_NAMES, check_mount_name, mount_directory,
    target_mirror_directory,
};

/// The exact file or directory default named by one authored row.
/// ```
/// use vibe_core::manifest::SourceSelector;
/// assert_eq!(SourceSelector::File("guide.md".into()).path(), "guide.md");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSelector {
    File(String),
    Directory(String),
}

impl SourceSelector {
    pub fn path(&self) -> &str {
        match self {
            Self::File(path) | Self::Directory(path) => path,
        }
    }
}

/// The semantic reader selected by the author, never inferred from a suffix.
/// ```
/// use vibe_core::manifest::SourceInterpretation;
/// let reader: SourceInterpretation = serde_json::from_str("\"commonmark\"")?;
/// assert_eq!(reader, SourceInterpretation::Commonmark);
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceInterpretation {
    VibeSpec,
    VibeDoc,
    Commonmark,
    XmlData,
    Opaque,
    /// A declared directory written in a dialect edition; it is lowered by its recipe and classifies no file (PROP-081 `#DIALECT-SOURCE-ROW`).
    Dialect,
}

/// Authored purpose, independent of the physical suffix.
/// ```
/// use vibe_core::manifest::SourceRole;
/// assert_eq!(serde_json::to_string(&SourceRole::Resource)?, "\"resource\"");
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceRole {
    Spec,
    Documentation,
    Resource,
}

/// Whether a declaration participates in scanning or explicit selection.
/// ```
/// use vibe_core::manifest::SourceLoading;
/// assert_eq!(serde_json::to_string(&SourceLoading::Explicit)?, "\"explicit\"");
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceLoading {
    Scan,
    Explicit,
}

/// The dialect, edition and mount of a dialect source row (PROP-081 `#DIALECT-ROW-TYPES`).
/// ```
/// use vibe_core::manifest::SourceDescriptor;
/// let row: SourceDescriptor = serde_json::from_value(serde_json::json!({
///     "directory": "openspec", "media": "text/markdown", "interpretation": "dialect",
///     "role": "spec", "loading": "scan",
///     "dialect": "openspec", "edition": "2.2", "mount": "openspec"
/// }))?;
/// let source = row.dialect().expect("a dialect row");
/// assert_eq!(source.mount, "openspec");
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-TYPES")]
pub struct DialectSource {
    pub dialect: String,
    pub edition: String,
    pub mount: String,
}

/// Validated authored interpretation. The host supplies separate provenance
/// for the selected declaration and witnessed source bytes.
/// ```
/// use vibe_core::manifest::SourceDescriptor;
/// let row: SourceDescriptor = serde_json::from_value(serde_json::json!({
///     "file": "guide.xml", "media": "text/markdown",
///     "interpretation": "vibe-spec", "role": "spec", "loading": "scan"
/// }))?;
/// assert_eq!(row.media(), "text/markdown");
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SourceDescriptorWire", into = "SourceDescriptorWire")]
pub struct SourceDescriptor {
    selector: SourceSelector,
    media: String,
    interpretation: SourceInterpretation,
    role: SourceRole,
    loading: SourceLoading,
    dialect: Option<DialectSource>,
    anchor: SourceAnchor,
}

impl SourceDescriptor {
    pub fn anchor(&self) -> SourceAnchor {
        self.anchor
    }

    pub fn selector(&self) -> &SourceSelector {
        &self.selector
    }

    pub fn media(&self) -> &str {
        &self.media
    }

    pub fn interpretation(&self) -> SourceInterpretation {
        self.interpretation
    }

    pub fn role(&self) -> SourceRole {
        self.role
    }

    pub fn loading(&self) -> SourceLoading {
        self.loading
    }

    /// The dialect, edition and mount; `Some` exactly when the interpretation is `dialect`.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-TYPES")]
    pub fn dialect(&self) -> Option<&DialectSource> {
        self.dialect.as_ref()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceDescriptorWire {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "selector_value"
    )]
    file: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "selector_value"
    )]
    directory: Option<String>,
    media: String,
    interpretation: SourceInterpretation,
    role: SourceRole,
    loading: SourceLoading,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dialect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mount: Option<String>,
    #[serde(default, skip_serializing_if = "SourceAnchor::is_project")]
    anchor: SourceAnchor,
}

fn selector_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

impl TryFrom<SourceDescriptorWire> for SourceDescriptor {
    type Error = String;

    fn try_from(mut value: SourceDescriptorWire) -> Result<Self, Self::Error> {
        let selector = match (value.file.take(), value.directory.take()) {
            (Some(path), None) => SourceSelector::File(path),
            (None, Some(path)) => SourceSelector::Directory(path),
            _ => return Err("source row requires exactly one `file` or `directory`".into()),
        };
        if !(value.interpretation == SourceInterpretation::Dialect
            && matches!(&selector, SourceSelector::Directory(path) if path == "."))
        {
            valid_source_path(selector.path())?;
        }
        if !valid_media(&value.media) {
            return Err("source `media` must be a normalized media type".into());
        }
        if value.anchor == SourceAnchor::Target
            && value.interpretation != SourceInterpretation::Dialect
        {
            return Err("anchor = target requires a dialect source".into());
        }
        let dialect = dialect_source(&value, &selector)?;
        let valid_pair = match (value.interpretation, value.role) {
            (SourceInterpretation::VibeSpec, SourceRole::Spec) => {
                matches!(value.media.as_str(), "text/markdown" | "application/xml")
            }
            (SourceInterpretation::VibeDoc, SourceRole::Documentation) => {
                value.media == "application/xml"
            }
            (
                SourceInterpretation::Commonmark,
                SourceRole::Documentation | SourceRole::Resource,
            ) => value.media == "text/markdown",
            (SourceInterpretation::XmlData, SourceRole::Resource) => {
                matches!(value.media.as_str(), "application/xml" | "text/xml")
                    || value.media.ends_with("+xml")
            }
            (SourceInterpretation::Opaque, SourceRole::Resource | SourceRole::Documentation) => {
                true
            }
            (SourceInterpretation::Dialect, SourceRole::Spec) => value.media == "text/markdown",
            _ => false,
        };
        if !valid_pair {
            return Err("source media, interpretation and role are incompatible".into());
        }
        Ok(Self {
            selector,
            media: value.media,
            interpretation: value.interpretation,
            role: value.role,
            loading: value.loading,
            anchor: value.anchor,
            dialect,
        })
    }
}

impl From<SourceDescriptor> for SourceDescriptorWire {
    fn from(value: SourceDescriptor) -> Self {
        let (file, directory) = match value.selector {
            SourceSelector::File(path) => (Some(path), None),
            SourceSelector::Directory(path) => (None, Some(path)),
        };
        let (dialect, edition, mount) = match value.dialect {
            Some(source) => (
                Some(source.dialect),
                Some(source.edition),
                Some(source.mount),
            ),
            None => (None, None, None),
        };
        Self {
            dialect,
            edition,
            mount,
            file,
            directory,
            media: value.media,
            interpretation: value.interpretation,
            role: value.role,
            loading: value.loading,
            anchor: value.anchor,
        }
    }
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-FIELD-RULES")]
fn dialect_source(
    value: &SourceDescriptorWire,
    selector: &SourceSelector,
) -> Result<Option<DialectSource>, String> {
    if value.interpretation != SourceInterpretation::Dialect {
        if value.dialect.is_some() || value.edition.is_some() || value.mount.is_some() {
            return Err("source keys `dialect`, `edition` and `mount` belong only to interpretation `dialect`".into());
        }
        return Ok(None);
    }
    let (Some(dialect), Some(edition), Some(mount)) =
        (&value.dialect, &value.edition, &value.mount)
    else {
        return Err(
            "a source row with interpretation `dialect` requires `dialect`, `edition` and `mount`"
                .into(),
        );
    };
    if matches!(selector, SourceSelector::File(_)) {
        return Err(
            "a source row with interpretation `dialect` selects a `directory`, never a `file`"
                .into(),
        );
    }
    if value.loading != SourceLoading::Scan {
        return Err("a source row with interpretation `dialect` requires loading `scan`".into());
    }
    if !mount::is_lower_word(dialect) || dialect == "native" {
        return Err(format!(
            "source `dialect` must match [a-z][a-z0-9-]* and must not be `native`, got `{dialect}`"
        ));
    }
    if !edition
        .split('.')
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(format!(
            "source `edition` must be decimal numbers joined by `.` such as `2.2`, got `{edition}`"
        ));
    }
    check_mount_name(mount).map_err(|_|format!("source `mount` must match [a-z][a-z0-9-]* and must not be boot, changes, common, modules, flows, skills or examples, got `{mount}`"))?;
    Ok(Some(DialectSource {
        dialect: dialect.clone(),
        edition: edition.clone(),
        mount: mount.clone(),
    }))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-IS-UNIQUE-IN-A-MANIFEST")]
fn check_dialect_rows(rows: &[SourceDescriptor]) -> Result<(), String> {
    let mut mounts = std::collections::BTreeMap::new();
    for (second, row) in rows.iter().enumerate() {
        if let Some(source) = row.dialect() {
            let mount = &source.mount;
            if let Some(first) = mounts.insert(mount, second) {
                return Err(format!(
                    "source rows {first} and {second} name the same mount `{mount}`"
                ));
            }
        }
    }
    for source in rows.iter().filter_map(SourceDescriptor::dialect) {
        let mount = &source.mount;
        let directory = mount_directory(mount);
        for row in rows {
            let path = row.selector().path();
            if path
                .strip_prefix(&directory)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with('/'))
            {
                return Err(format!(
                    "source path `{path}` lies inside `{directory}`, the lowered tree of the dialect row with mount `{mount}`"
                ));
            }
        }
    }
    Ok(())
}

fn valid_media(media: &str) -> bool {
    let Some((kind, subtype)) = media.split_once('/') else {
        return false;
    };
    !kind.is_empty()
        && !subtype.is_empty()
        && !subtype.contains('/')
        && [kind, subtype].iter().all(|part| {
            part.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'-' | b'+' | b'_')
            })
        })
}

pub(in crate::manifest) fn valid_source_path(path: &str) -> Result<(), String> {
    declarant_path(Path::new(path))
        .map_err(|fault| format!("source path `{path}`: {}", fault.reason()))?;
    if layout::is_reserved_boot_source(Path::new(path)) {
        // Either a generated artifact or the authored system-prompt template
        // (PROP-076 `#SYS-SELF-INCLUSION`). The two roles differ in who owns
        // the file, but neither may ever be declared as a source row: an
        // output listed in its own inputs is a self-include, and the
        // template would be delivered twice.
        return Err(format!(
            "source path `{path}` names a reserved boot path — a generated boot output or the \
             authored system-prompt template"
        ));
    }
    Ok(())
}

/// Whether a present `sources` list opts its node into explicit classification:
/// an empty list does, a list of dialect rows only does not, any other list does
/// (PROP-081 `#DIALECT-ROW-DOES-NOT-CLASSIFY`).
///
/// ```
/// assert!(vibe_core::manifest::sources_opt_in(&[]));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY")]
pub fn sources_opt_in(rows: &[SourceDescriptor]) -> bool {
    rows.is_empty() || rows.iter().any(|row| row.dialect().is_none())
}

/// Whether the node path `path` is the mount directory of a dialect row of
/// `rows` or lies inside it (PROP-081 `#MOUNT-IS-NOT-A-SOURCE`).
///
/// ```
/// assert!(!vibe_core::manifest::in_mount_directory(&[], "vibevm/vibespecs/openspec"));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#MOUNT-IS-NOT-A-SOURCE")]
pub fn in_mount_directory(rows: &[SourceDescriptor], path: &str) -> bool {
    rows.iter()
        .filter_map(SourceDescriptor::dialect)
        .any(|source| {
            let directory = mount_directory(&source.mount);
            path == directory
                || path
                    .strip_prefix(directory.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
}

/// The dialect rows of a node manifest, in manifest order: `[[package.sources]]`
/// of a package, otherwise `[[project.sources]]` (PROP-081 `#DIALECT-SOURCE-ROW`).
///
/// ```
/// let manifest = vibe_core::manifest::Manifest::parse_str("[project]\nname = 'demo'\nversion = '1.0.0'\n").unwrap();
/// assert!(vibe_core::manifest::dialect_rows(&manifest).is_empty());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-ROW")]
pub fn dialect_rows(manifest: &Manifest) -> Vec<(&SourceDescriptor, &DialectSource)> {
    let rows = match &manifest.package {
        Some(package) => package.sources.as_deref(),
        None => manifest
            .project
            .as_ref()
            .and_then(|project| project.sources.as_deref()),
    };
    rows.unwrap_or(&[])
        .iter()
        .filter_map(|row| row.dialect().map(|source| (row, source)))
        .collect()
}

/// Pure selection result. `NeedsInput` names the exact logical resource and
/// the conflicting declaration rows in their authored order.
/// ```
/// use vibe_core::manifest::{select_source_rows, SelectedSource};
/// assert!(matches!(select_source_rows("org.demo/docs", &[], "guide.md"),
///     Ok(SelectedSource::Unclassified { .. })));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectedSource<'a> {
    Unclassified {
        identity: String,
    },
    Descriptor {
        identity: String,
        declaration_index: usize,
        descriptor: &'a SourceDescriptor,
    },
    NeedsInput {
        identity: String,
        declaration_indices: Vec<usize>,
    },
}

/// Invalid authored paths are errors, rather than unclassified sources.
/// ```
/// use vibe_core::manifest::{select_source_rows, SourceSelectionError};
/// assert!(matches!(select_source_rows("org.demo/docs", &[], "../guide.md"),
///     Err(SourceSelectionError::InvalidPath(_))));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSelectionError {
    InvalidPath(String),
}

impl PackageMeta {
    /// Resolve one normalized package-relative file. No suffix or content is
    /// consulted; package format and boot linkage remain independent.
    pub fn select_source(&self, file: &str) -> Result<SelectedSource<'_>, SourceSelectionError> {
        select_source_rows(
            &format!("{}/{}", self.group, self.name),
            self.sources.as_deref().unwrap_or(&[]),
            file,
        )
    }
}

/// One precedence law for package and opt-in project descriptors. `coordinate`
/// normally comes from the caller's validated `group/name` manifest identity.
/// Non-addressing scoped consumers may supply a diagnostic root label and
/// discard the returned identity; the selector never validates or grants a
/// native coordinate. It reads neither filesystem metadata nor source bytes.
/// Dialect rows classify no file, and a file of a mount directory is unclassified (PROP-081 `#DIALECT-ROW-DOES-NOT-CLASSIFY`).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-DESCRIPTOR-PRECEDENCE")]
pub fn select_source_rows<'a>(
    coordinate: &str,
    rows: &'a [SourceDescriptor],
    file: &str,
) -> Result<SelectedSource<'a>, SourceSelectionError> {
    valid_source_path(file).map_err(SourceSelectionError::InvalidPath)?;
    let identity = format!("{coordinate}:{file}");
    if in_mount_directory(rows, file) {
        return Ok(SelectedSource::Unclassified { identity });
    }
    let mut best: Option<(u8, usize)> = None;
    let mut winners = Vec::new();
    for (index, descriptor) in rows.iter().enumerate() {
        if descriptor.dialect().is_some() {
            continue;
        }
        let specificity = match descriptor.selector() {
            SourceSelector::File(path) if path == file => Some((1, path.split('/').count())),
            SourceSelector::Directory(path)
                if file
                    .strip_prefix(path)
                    .is_some_and(|suffix| suffix.starts_with('/')) =>
            {
                Some((0, path.split('/').count()))
            }
            _ => None,
        };
        if let Some(specificity) = specificity {
            if best.is_none_or(|previous| specificity > previous) {
                best = Some(specificity);
                winners.clear();
            }
            if best == Some(specificity) {
                winners.push(index);
            }
        }
    }
    let Some(&first) = winners.first() else {
        return Ok(SelectedSource::Unclassified { identity });
    };
    if winners.iter().any(|index| rows[*index] != rows[first]) {
        return Ok(SelectedSource::NeedsInput {
            identity,
            declaration_indices: winners,
        });
    }
    Ok(SelectedSource::Descriptor {
        identity,
        declaration_index: first,
        descriptor: &rows[first],
    })
}

#[cfg(test)]
mod classify_tests;
#[cfg(test)]
mod dialect_tests;
#[cfg(test)]
mod tests;

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#MOUNTS-ARE-UNIQUE")]
pub(crate) fn declared_sources<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Vec<crate::manifest::SourceDescriptor>>, D::Error> {
    let rows = Vec::<SourceDescriptor>::deserialize(d)?;
    check_dialect_rows(&rows).map_err(serde::de::Error::custom)?;
    Ok(Some(rows))
}
