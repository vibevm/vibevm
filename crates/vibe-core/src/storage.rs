//! Pure storage-library data types and TOML configuration helpers for
//! `<settings>/storage.toml` and `vibe-library.toml` markers.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries");

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use specmark::spec;

use crate::manifest::is_portable_token;

/// The id of the implicit library at `<settings>/opt`.
pub const DEFAULT_LIBRARY: &str = "default";

/// The id of the library at the install root store the user home's
/// applications follow (`PROP-019#install-root`): listed in `storage.toml`
/// on the first installation that lands there, so the PATH proxy and every
/// older vibe resolve it like any configured library.
pub const INSTALL_ROOT_LIBRARY: &str = "install-root";

/// The marker file that proves a directory is the library it claims to be.
pub const LIBRARY_MARKER: &str = "vibe-library.toml";

/// One configured library: a stable id and an absolute directory.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_core::storage::Library;
///
/// let lib = Library {
///     id: "usb".into(),
///     path: PathBuf::from("/mnt/usb/vibe"),
/// };
/// assert_eq!(lib.id, "usb");
/// assert_eq!(
///     lib.vibedeps_store_root(),
///     PathBuf::from("/mnt/usb/vibe/store/vibedeps")
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
pub struct Library {
    pub id: String,
    pub path: PathBuf,
}

impl Library {
    /// Content-addressed `vibedeps` store directory under this library
    /// (`<library_path>/store/vibedeps`).
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_core::storage::Library;
    ///
    /// let lib = Library {
    ///     id: "fast".into(),
    ///     path: PathBuf::from("/srv/vibe-lib"),
    /// };
    /// assert_eq!(
    ///     lib.vibedeps_store_root(),
    ///     PathBuf::from("/srv/vibe-lib/store/vibedeps")
    /// );
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
    pub fn vibedeps_store_root(&self) -> PathBuf {
        self.path.join("store").join("vibedeps")
    }
}

/// The `<settings>/storage.toml` document. The default library is implicit
/// and never listed.
///
/// ```
/// use vibe_core::storage::StorageConfig;
///
/// let cfg = StorageConfig::parse_toml(
///     "[[library]]\nid = \"usb\"\npath = \"/mnt/usb\"\n",
/// )
/// .unwrap();
/// assert_eq!(cfg.libraries.len(), 1);
/// assert_eq!(cfg.libraries[0].id, "usb");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
pub struct StorageConfig {
    #[serde(default, rename = "library", skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<Library>,
}

/// The `vibe-library.toml` marker inside a library directory.
///
/// ```
/// use vibe_core::storage::LibraryMarker;
///
/// let marker: LibraryMarker = toml::from_str(
///     "id = \"usb\"\ncreated = \"2026-01-01T00:00:00Z\"\n",
/// )
/// .unwrap();
/// assert_eq!(marker.id, "usb");
/// assert_eq!(marker.created, "2026-01-01T00:00:00Z");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
pub struct LibraryMarker {
    pub id: String,
    pub created: String,
}

/// Why parsing, validating or loading `storage.toml` failed.
///
/// ```
/// use vibe_core::storage::{StorageConfig, StorageConfigError};
///
/// let err = StorageConfig::parse_toml(
///     "[[library]]\nid = \"default\"\npath = \"/x\"\n",
/// )
/// .unwrap_err();
/// assert!(matches!(err, StorageConfigError::Invalid { .. }));
/// ```
#[derive(Debug, thiserror::Error)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
pub enum StorageConfigError {
    #[error(
        "could not read `{path}`: {source} (fix: verify file permissions and path; see spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries)"
    )]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(
        "{reason} (fix: repair storage.toml syntax; see spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries)"
    )]
    Parse { reason: String },
    #[error(
        "{reason} (fix: check library ids and absolute paths in storage.toml; see spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries)"
    )]
    Invalid { reason: String },
}

impl StorageConfig {
    /// Parse and validate a `storage.toml` document from TOML text.
    ///
    /// ```
    /// use vibe_core::storage::StorageConfig;
    ///
    /// let empty = StorageConfig::parse_toml("").unwrap();
    /// assert!(empty.libraries.is_empty());
    /// assert!(StorageConfig::parse_toml("[[library]]\nid = \"a\"\npath = \"rel\"\n").is_err());
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
    pub fn parse_toml(text: &str) -> Result<Self, StorageConfigError> {
        let config: Self = toml::from_str(text).map_err(|error| StorageConfigError::Parse {
            reason: error.to_string(),
        })?;
        config.validate()?;
        Ok(config)
    }

    /// Read, parse and validate `storage.toml` at `path`. A missing file is
    /// treated as an empty configuration (only the implicit default library).
    ///
    /// ```
    /// use vibe_core::storage::StorageConfig;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let missing = dir.path().join("storage.toml");
    /// assert!(StorageConfig::load_from_path(&missing).unwrap().libraries.is_empty());
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
    pub fn load_from_path(path: &Path) -> Result<Self, StorageConfigError> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse_toml(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(StorageConfigError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Validate all configured library rows: portable ids other than
    /// `default`, unique ids, and absolute paths.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_core::storage::{Library, StorageConfig};
    ///
    /// let ok = StorageConfig {
    ///     libraries: vec![Library {
    ///         id: "usb".into(),
    ///         path: PathBuf::from("/mnt/usb"),
    ///     }],
    /// };
    /// assert!(ok.validate().is_ok());
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#storage-libraries")]
    pub fn validate(&self) -> Result<(), StorageConfigError> {
        let mut ids = BTreeSet::new();
        for library in &self.libraries {
            if !is_portable_token(&library.id) || library.id == DEFAULT_LIBRARY {
                return Err(StorageConfigError::Invalid {
                    reason: format!(
                        "library id `{}` must be a portable token other than `default`",
                        library.id
                    ),
                });
            }
            if !ids.insert(library.id.as_str()) {
                return Err(StorageConfigError::Invalid {
                    reason: format!("library id `{}` is listed twice", library.id),
                });
            }
            if !library.path.is_absolute() {
                return Err(StorageConfigError::Invalid {
                    reason: format!(
                        "library `{}` path `{}` is not absolute",
                        library.id,
                        library.path.display()
                    ),
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_config_round_trips_and_omits_empty_libraries() {
        let empty = StorageConfig::default();
        let rendered_empty = toml::to_string(&empty).unwrap();
        assert!(rendered_empty.trim().is_empty(), "{rendered_empty}");

        let dir = tempfile::tempdir().unwrap();
        let lib_path = dir.path().join("fast");
        let cfg = StorageConfig {
            libraries: vec![Library {
                id: "fast".into(),
                path: lib_path.clone(),
            }],
        };
        let rendered = toml::to_string(&cfg).unwrap();
        let parsed = StorageConfig::parse_toml(&rendered).unwrap();
        assert_eq!(parsed, cfg);
        assert_eq!(
            parsed.libraries[0].vibedeps_store_root(),
            lib_path.join("store").join("vibedeps")
        );
    }

    #[test]
    fn load_from_path_reads_existing_and_defaults_on_missing() {
        let dir = tempfile::tempdir().unwrap();
        let storage_path = dir.path().join("storage.toml");
        assert!(
            StorageConfig::load_from_path(&storage_path)
                .unwrap()
                .libraries
                .is_empty()
        );

        let disk = dir.path().join("disk");
        let body = format!(
            "[[library]]\nid = \"disk\"\npath = {}\n",
            toml::Value::String(disk.display().to_string())
        );
        fs::write(&storage_path, body).unwrap();
        let loaded = StorageConfig::load_from_path(&storage_path).unwrap();
        assert_eq!(loaded.libraries.len(), 1);
        assert_eq!(loaded.libraries[0].id, "disk");
        assert_eq!(loaded.libraries[0].path, disk);
    }

    #[test]
    fn parse_toml_rejects_invalid_and_unknown_rows() {
        let dir = tempfile::tempdir().unwrap();
        let abs = toml::Value::String(dir.path().join("x").display().to_string());
        let abs_y = toml::Value::String(dir.path().join("y").display().to_string());
        for text in [
            format!("[[library]]\nid = \"default\"\npath = {abs}\n"),
            format!("[[library]]\nid = \"Upper\"\npath = {abs}\n"),
            "[[library]]\nid = \"a\"\npath = \"relative\"\n".to_string(),
            format!(
                "[[library]]\nid = \"a\"\npath = {abs}\n[[library]]\nid = \"a\"\npath = {abs_y}\n"
            ),
            format!("[[library]]\nid = \"a\"\npath = {abs}\nextra = 1\n"),
        ] {
            assert!(StorageConfig::parse_toml(&text).is_err(), "{text}");
        }
    }

    #[test]
    fn library_marker_round_trips() {
        let marker = LibraryMarker {
            id: "usb".into(),
            created: "2026-12-07T00:00:00Z".into(),
        };
        let rendered = toml::to_string(&marker).unwrap();
        let back: LibraryMarker = toml::from_str(&rendered).unwrap();
        assert_eq!(back, marker);
    }
}
