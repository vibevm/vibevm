//! Deterministic root hygiene dotfiles for `vibevm/vibedeps/`.
//!
//! Maintained exclusively at the `vibedeps` root directory — never inside
//! versioned package slots — so git, editors, and formatters preserve exact
//! materialized slot bytes for PROP-072 SHA-256 verification.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::fs;
use std::io::Write;
use std::path::Path;

use specmark::spec;

use crate::{WorkspaceError, safe_file};

/// Filenames of the three managed root hygiene dotfiles at `vibevm/vibedeps/`.
pub const MANAGED_HYGIENE_DOTFILES: [&str; 3] = [".gitattributes", ".editorconfig", ".gitignore"];

/// Exact managed content of `vibevm/vibedeps/.gitattributes`.
pub const GITATTRIBUTES_CONTENT: &str = "# Managed by VibeVM — preserve exact materialized slot bytes for PROP-072 SHA-256 verification.\n\
* -text\n";

/// Exact managed content of `vibevm/vibedeps/.editorconfig`.
pub const EDITORCONFIG_CONTENT: &str = "# Managed by VibeVM — prevent editors/formatters from altering PROP-072 materialized bytes.\n\
[*]\n\
trim_trailing_whitespace = false\n\
insert_final_newline = false\n";

/// Summary of which managed root hygiene dotfiles were created or updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HygieneReport {
    /// `true` when `.gitattributes` was created or updated.
    pub gitattributes_written: bool,
    /// `true` when `.editorconfig` was created or updated.
    pub editorconfig_written: bool,
    /// `true` when `.gitignore` had build-output ignore rules appended.
    pub gitignore_updated: bool,
}

impl HygieneReport {
    /// `true` when any managed root hygiene dotfile was written or updated.
    #[must_use]
    pub fn any_changed(self) -> bool {
        self.gitattributes_written || self.editorconfig_written || self.gitignore_updated
    }
}

/// `true` iff `name` is one of the three managed `vibedeps/` root hygiene
/// dotfiles (`.gitattributes`, `.editorconfig`, `.gitignore`).
#[must_use]
pub fn is_managed_hygiene_dotfile(name: &str) -> bool {
    MANAGED_HYGIENE_DOTFILES.contains(&name)
}

/// `true` when `vibedeps_root` exists as a directory and contains at least one
/// entry beyond the three managed root hygiene dotfiles (for example, a
/// materialized package slot directory). A cleaned committed `vibedeps/` root
/// holding only `.gitattributes`, `.editorconfig`, and `.gitignore` returns
/// `Ok(false)`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub fn has_materialised_entries(vibedeps_root: &Path) -> Result<bool, WorkspaceError> {
    let entries = match fs::read_dir(vibedeps_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(io_err(vibedeps_root, error)),
    };
    for entry in entries {
        let entry = entry.map_err(|error| io_err(vibedeps_root, error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| io_err(&entry.path(), error))?;
        let is_managed = file_type.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(is_managed_hygiene_dotfile);
        if !is_managed {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Deterministically ensure the three managed hygiene dotfiles exist at the
/// `vibedeps_root` directory (never inside individual version slots).
///
/// - `.gitattributes` pins `* -text` so git never converts LF/CRLF inside slots.
/// - `.editorconfig` disables whitespace trimming and final-newline insertion.
/// - `.gitignore` delegates to [`super::ensure_build_output_ignores`] so
///   `**/target/` and `**/node_modules/` remain ignored without clobbering
///   custom rules.
///
/// ```
/// use vibe_workspace::vibedeps::{
///     EDITORCONFIG_CONTENT, GITATTRIBUTES_CONTENT, ensure_vibedeps_hygiene,
/// };
///
/// let dir = tempfile::tempdir().unwrap();
/// let root = dir.path().join("vibedeps");
/// let first = ensure_vibedeps_hygiene(&root).unwrap();
/// assert!(first.any_changed());
/// assert_eq!(
///     std::fs::read_to_string(root.join(".gitattributes")).unwrap(),
///     GITATTRIBUTES_CONTENT
/// );
/// assert_eq!(
///     std::fs::read_to_string(root.join(".editorconfig")).unwrap(),
///     EDITORCONFIG_CONTENT
/// );
/// let second = ensure_vibedeps_hygiene(&root).unwrap();
/// assert!(!second.any_changed());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub fn ensure_vibedeps_hygiene(vibedeps_root: &Path) -> Result<HygieneReport, WorkspaceError> {
    fs::create_dir_all(vibedeps_root).map_err(|error| io_err(vibedeps_root, error))?;
    let gitattributes_written =
        ensure_exact_dotfile(&vibedeps_root.join(".gitattributes"), GITATTRIBUTES_CONTENT)?;
    let editorconfig_written =
        ensure_exact_dotfile(&vibedeps_root.join(".editorconfig"), EDITORCONFIG_CONTENT)?;
    let gitignore_updated = super::build_ignore::ensure_build_output_ignores(vibedeps_root)?;
    Ok(HygieneReport {
        gitattributes_written,
        editorconfig_written,
        gitignore_updated,
    })
}

fn ensure_exact_dotfile(path: &Path, expected: &str) -> Result<bool, WorkspaceError> {
    safe_file::preflight_absent_or_regular(path).map_err(|error| io_err(path, error))?;
    match fs::read(path) {
        Ok(bytes) if bytes == expected.as_bytes() => return Ok(false),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(io_err(path, error)),
    }
    let parent = path.parent().ok_or_else(|| WorkspaceError::Io {
        path: path.to_path_buf(),
        reason: "hygiene dotfile path has no parent directory".to_string(),
    })?;
    let mut temp = tempfile::Builder::new()
        .prefix(".vibe-hygiene-")
        .tempfile_in(parent)
        .map_err(|error| io_err(path, error))?;
    temp.as_file_mut()
        .write_all(expected.as_bytes())
        .and_then(|()| temp.as_file_mut().flush())
        .map_err(|error| io_err(path, error))?;
    safe_file::preflight_absent_or_regular(path).map_err(|error| io_err(path, error))?;
    temp.into_temp_path()
        .persist(path)
        .map_err(|error| io_err(path, error.error))?;
    Ok(true)
}

fn io_err(path: &Path, error: std::io::Error) -> WorkspaceError {
    WorkspaceError::Io {
        path: path.to_path_buf(),
        reason: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vibedeps::BUILD_OUTPUT_IGNORES;

    #[test]
    fn creates_all_three_managed_dotfiles_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vibevm/vibedeps");

        let first = ensure_vibedeps_hygiene(&root).unwrap();
        assert_eq!(
            first,
            HygieneReport {
                gitattributes_written: true,
                editorconfig_written: true,
                gitignore_updated: true,
            }
        );
        assert!(first.any_changed());
        assert_eq!(
            fs::read_to_string(root.join(".gitattributes")).unwrap(),
            GITATTRIBUTES_CONTENT
        );
        assert_eq!(
            fs::read_to_string(root.join(".editorconfig")).unwrap(),
            EDITORCONFIG_CONTENT
        );
        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        for rule in BUILD_OUTPUT_IGNORES {
            assert!(
                gitignore.lines().any(|line| line == rule),
                "missing rule `{rule}` in:\n{gitignore}"
            );
        }

        let second = ensure_vibedeps_hygiene(&root).unwrap();
        assert_eq!(second, HygieneReport::default());
        assert!(!second.any_changed());
    }

    #[test]
    fn restores_drifted_gitattributes_and_editorconfig_while_preserving_custom_gitignore() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vibevm/vibedeps");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".gitattributes"), "* text=auto\n").unwrap();
        fs::write(
            root.join(".editorconfig"),
            "[*]\ninsert_final_newline = true\n",
        )
        .unwrap();
        fs::write(root.join(".gitignore"), "# custom rule\ncustom-out/\n").unwrap();

        let report = ensure_vibedeps_hygiene(&root).unwrap();
        assert!(report.gitattributes_written);
        assert!(report.editorconfig_written);
        assert!(report.gitignore_updated);

        assert_eq!(
            fs::read_to_string(root.join(".gitattributes")).unwrap(),
            GITATTRIBUTES_CONTENT
        );
        assert_eq!(
            fs::read_to_string(root.join(".editorconfig")).unwrap(),
            EDITORCONFIG_CONTENT
        );
        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert!(gitignore.starts_with("# custom rule\ncustom-out/\n"));
        for rule in BUILD_OUTPUT_IGNORES {
            assert!(gitignore.lines().any(|line| line == rule));
        }
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlink_at_hygiene_dotfile() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vibevm/vibedeps");
        fs::create_dir_all(&root).unwrap();
        let outside = dir.path().join("outside");
        fs::write(&outside, "secret").unwrap();
        std::os::unix::fs::symlink(&outside, root.join(".gitattributes")).unwrap();

        let err = ensure_vibedeps_hygiene(&root).unwrap_err();
        assert!(err.to_string().contains("symbolic-link"), "{err}");
        assert_eq!(fs::read_to_string(&outside).unwrap(), "secret");
    }

    #[test]
    fn recognizes_exact_managed_hygiene_dotfile_names() {
        for name in MANAGED_HYGIENE_DOTFILES {
            assert!(is_managed_hygiene_dotfile(name));
        }
        assert!(!is_managed_hygiene_dotfile(".vibe-slot.toml"));
        assert!(!is_managed_hygiene_dotfile("org.vibevm.demo"));
    }
}
