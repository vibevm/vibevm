//! Persistent multi-repo registry (`~/.config/vwt/repos.toml`) for `vwt list --all`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{WtError, WtResult};

/// Entry stored in the multi-repo registry (`~/.config/vwt/repos.toml`).
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::slots::RegisteredRepo;
///
/// let entry = RegisteredRepo {
///     name: "demo".into(),
///     git_common_dir: PathBuf::from("/ws/demo/.git"),
///     repo_root: PathBuf::from("/ws/demo"),
/// };
/// assert_eq!(entry.name, "demo");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct RegisteredRepo {
    /// Display name of the repository.
    pub name: String,
    /// Canonical `git-common-dir` used as stable primary key.
    pub git_common_dir: PathBuf,
    /// Logical repository container root.
    pub repo_root: PathBuf,
}

/// Persistent multi-repo registry (`~/.config/vwt/repos.toml`) supporting `vwt list --all`.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::slots::{RegisteredRepo, RepoRegistry};
///
/// let dir = tempfile::tempdir().unwrap();
/// let path = dir.path().join("repos.toml");
/// let mut reg = RepoRegistry::default();
/// reg.register(RegisteredRepo {
///     name: "demo".into(),
///     git_common_dir: PathBuf::from("/ws/demo/.git"),
///     repo_root: PathBuf::from("/ws/demo"),
/// });
/// reg.save(&path).unwrap();
/// let loaded = RepoRegistry::load(&path).unwrap();
/// assert_eq!(loaded.repos.len(), 1);
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct RepoRegistry {
    /// Registered repositories deduplicated by `git_common_dir`.
    pub repos: Vec<RegisteredRepo>,
}

impl RepoRegistry {
    /// Load `repos.toml` from `path`, returning an empty registry if missing.
    ///
    /// ```
    /// use vibe_wt::slots::RepoRegistry;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let reg = RepoRegistry::load(&dir.path().join("repos.toml")).unwrap();
    /// assert!(reg.repos.is_empty());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn load(path: &Path) -> WtResult<Self> {
        match fs::read_to_string(path) {
            Ok(raw) => toml::from_str(&raw).map_err(|err| WtError::ConfigParse {
                path: path.to_path_buf(),
                message: err.to_string(),
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(WtError::io(path, err)),
        }
    }

    /// Persist `repos.toml` to `path`.
    ///
    /// ```
    /// use vibe_wt::slots::RepoRegistry;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let path = dir.path().join("repos.toml");
    /// RepoRegistry::default().save(&path).unwrap();
    /// assert!(path.exists());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn save(&self, path: &Path) -> WtResult<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| WtError::io(parent, err))?;
        }
        let encoded = toml::to_string_pretty(self).map_err(|err| WtError::ConfigSerialize {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?;
        fs::write(path, encoded).map_err(|err| WtError::io(path, err))
    }

    /// Upsert a repository entry keyed by `git_common_dir`.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_wt::slots::{RegisteredRepo, RepoRegistry};
    ///
    /// let mut reg = RepoRegistry::default();
    /// let entry = RegisteredRepo {
    ///     name: "a".into(),
    ///     git_common_dir: PathBuf::from("/a/.git"),
    ///     repo_root: PathBuf::from("/a"),
    /// };
    /// reg.register(entry.clone());
    /// reg.register(entry);
    /// assert_eq!(reg.repos.len(), 1);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn register(&mut self, entry: RegisteredRepo) {
        if let Some(existing) = self
            .repos
            .iter_mut()
            .find(|r| r.git_common_dir == entry.git_common_dir)
        {
            *existing = entry;
        } else {
            self.repos.push(entry);
        }
    }

    /// Remove the repository entry matching `git_common_dir`.
    ///
    /// ```
    /// use std::path::{Path, PathBuf};
    /// use vibe_wt::slots::{RegisteredRepo, RepoRegistry};
    ///
    /// let mut reg = RepoRegistry::default();
    /// reg.register(RegisteredRepo {
    ///     name: "a".into(),
    ///     git_common_dir: PathBuf::from("/a/.git"),
    ///     repo_root: PathBuf::from("/a"),
    /// });
    /// assert!(reg.unregister(Path::new("/a/.git")));
    /// assert!(reg.repos.is_empty());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn unregister(&mut self, git_common_dir: &Path) -> bool {
        let before = self.repos.len();
        self.repos.retain(|r| r.git_common_dir != git_common_dir);
        self.repos.len() != before
    }
}
