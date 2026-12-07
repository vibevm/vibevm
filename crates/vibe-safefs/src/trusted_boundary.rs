//! Opt-in trusted boundary policy for `vibevm/vibedeps/` symlinks and junctions.
//!
//! Default [`TrustedVibedepsPolicy::strict`] enforces 100% strict `no-follow`.
//! [`TrustedVibedepsPolicy::with_trusted_roots`] allows crossing at most one
//! configured boundary (`vibevm/vibedeps` root OR a single version slot
//! `vibevm/vibedeps/<pkg>/<ver>`) when its canonical target lies inside one of
//! `trusted_roots`, while every file and subdirectory read inside the slot
//! still uses strict `open_dir_nofollow` / no-follow opens.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use cap_fs_ext::DirExt;
use specmark::spec;

use crate::component::ensure_safe_component;
use crate::project::absolute::{absolute_parts, open_anchor};
use crate::{Pinned, Project};

const REQ: &str = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW";

/// Failure returned when opening a `vibedeps` root or slot under [`TrustedVibedepsPolicy`].
///
/// ```
/// use std::path::PathBuf;
/// use vibe_safefs::TrustedBoundaryError;
///
/// let err = TrustedBoundaryError::StrictNoFollow { path: PathBuf::from("/ws/vibevm/vibedeps") };
/// assert!(err.to_string().contains("PROP-072#SOURCE-INSTALLED-READ-LAW"));
/// ```
#[derive(Debug)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub enum TrustedBoundaryError {
    /// Symlink or junction encountered under the default strict `no-follow` policy.
    StrictNoFollow { path: PathBuf },
    /// Boundary symlink/junction target resolves outside all configured trusted roots.
    UntrustedTarget { link: PathBuf, target: PathBuf },
    /// Symlink/junction at a non-boundary component or second boundary crossing.
    DisallowedBoundaryComponent { path: PathBuf },
    /// Invalid or unsafe relative slot path.
    InvalidPath { path: PathBuf, reason: String },
    /// Missing directory component.
    NotFound { path: PathBuf },
    /// Filesystem I/O failure.
    Io { path: PathBuf, source: io::Error },
    /// Capability-pinning failure on a verified canonical target.
    Capability { path: PathBuf, reason: String },
}

impl fmt::Display for TrustedBoundaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StrictNoFollow { path } => write!(
                f,
                "refused symlink/junction at `{}` under strict no-follow policy ({REQ}); fix: replace with a real directory or configure `[linking] mode = \"symlink\"` with trusted roots in `storage.toml` or `linking.vibedeps_target`",
                path.display()
            ),
            Self::UntrustedTarget { link, target } => write!(
                f,
                "refused untrusted boundary symlink `{}` -> `{}` outside configured trusted roots ({REQ}); fix: repoint into a registered `storage.toml` library store root or `linking.vibedeps_target`",
                link.display(),
                target.display()
            ),
            Self::DisallowedBoundaryComponent { path } => write!(
                f,
                "refused symlink/junction at non-boundary component `{}` ({REQ}); fix: only `vibevm/vibedeps` or one slot `vibevm/vibedeps/<pkg>/<ver>` may cross a trusted boundary",
                path.display()
            ),
            Self::InvalidPath { path, reason } => write!(
                f,
                "invalid vibedeps path `{}`: {reason} ({REQ}); fix: pass a clean relative `vibevm/vibedeps/<pkg>/<ver>` path",
                path.display()
            ),
            Self::NotFound { path } => write!(
                f,
                "vibedeps path `{}` does not exist ({REQ}); fix: run `vibe install` to materialise the slot",
                path.display()
            ),
            Self::Io { path, source } => write!(
                f,
                "filesystem error inspecting `{}`: {source} ({REQ}); fix: verify directory permissions and filesystem health",
                path.display()
            ),
            Self::Capability { path, reason } => write!(
                f,
                "failed to pin capability for `{}`: {reason} ({REQ}); fix: ensure target contains no symlinks and remains readable",
                path.display()
            ),
        }
    }
}

impl std::error::Error for TrustedBoundaryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Policy governing whether one configured `vibedeps` boundary symlink or
/// Windows NTFS junction may be crossed when pinning a dependency slot.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_safefs::TrustedVibedepsPolicy;
///
/// assert!(TrustedVibedepsPolicy::strict().is_strict());
/// let opt = TrustedVibedepsPolicy::with_trusted_roots(vec![PathBuf::from("/srv/store/vibedeps")]);
/// assert!(!opt.is_strict());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub struct TrustedVibedepsPolicy {
    trusted_roots: Vec<PathBuf>,
}

impl TrustedVibedepsPolicy {
    /// Construct the default 100% strict `no-follow` policy.
    ///
    /// ```
    /// use vibe_safefs::TrustedVibedepsPolicy;
    /// assert!(TrustedVibedepsPolicy::strict().is_strict());
    /// ```
    #[must_use]
    pub fn strict() -> Self {
        Self {
            trusted_roots: Vec::new(),
        }
    }

    /// Construct an opt-in policy trusting canonical targets inside `roots`.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_safefs::TrustedVibedepsPolicy;
    /// let p = TrustedVibedepsPolicy::with_trusted_roots(vec![PathBuf::from("/data/store")]);
    /// assert_eq!(p.trusted_roots().len(), 1);
    /// ```
    #[must_use]
    pub fn with_trusted_roots(roots: Vec<PathBuf>) -> Self {
        Self {
            trusted_roots: roots,
        }
    }

    /// Return `true` when strict `no-follow` is active (no trusted roots configured).
    ///
    /// ```
    /// use vibe_safefs::TrustedVibedepsPolicy;
    /// assert!(TrustedVibedepsPolicy::strict().is_strict());
    /// ```
    #[must_use]
    pub fn is_strict(&self) -> bool {
        self.trusted_roots.is_empty()
    }

    /// Return the configured trusted root directories.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_safefs::TrustedVibedepsPolicy;
    /// let p = TrustedVibedepsPolicy::with_trusted_roots(vec![PathBuf::from("/a")]);
    /// assert_eq!(p.trusted_roots(), &[PathBuf::from("/a")]);
    /// ```
    #[must_use]
    pub fn trusted_roots(&self) -> &[PathBuf] {
        &self.trusted_roots
    }

    /// Return `true` when `target` canonicalizes to a directory inside a trusted root.
    ///
    /// ```
    /// use vibe_safefs::TrustedVibedepsPolicy;
    /// let dir = tempfile::tempdir().unwrap();
    /// let store = dir.path().join("store");
    /// let slot = store.join("org.demo.pkg/1.0.0/abcd1234abcd1234");
    /// std::fs::create_dir_all(&slot).unwrap();
    /// assert!(TrustedVibedepsPolicy::with_trusted_roots(vec![store]).is_target_trusted(&slot));
    /// assert!(!TrustedVibedepsPolicy::strict().is_target_trusted(&slot));
    /// ```
    #[must_use]
    pub fn is_target_trusted(&self, target: &Path) -> bool {
        let Ok(canon) = fs::canonicalize(target) else {
            return false;
        };
        canon.is_dir() && self.canonical_target_is_trusted(&canon, false)
    }

    /// Pin the `vibedeps` root under `project`, crossing at most its final component
    /// when it is a trusted boundary symlink/junction.
    ///
    /// ```
    /// use vibe_safefs::{Project, TrustedVibedepsPolicy};
    /// let dir = tempfile::tempdir().unwrap();
    /// std::fs::create_dir_all(dir.path().join("vibevm/vibedeps")).unwrap();
    /// let project = Project::open(dir.path()).unwrap();
    /// let root = TrustedVibedepsPolicy::strict().open_vibedeps_root(&project, &["vibevm", "vibedeps"]).unwrap();
    /// assert_eq!(root.path(), dir.path().join("vibevm/vibedeps"));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
    pub fn open_vibedeps_root(
        &self,
        project: &Project,
        vibedeps_root_components: &[&str],
    ) -> Result<Pinned, TrustedBoundaryError> {
        self.open_vibedeps_root_tracked(project, vibedeps_root_components)
            .map(|(pinned, _)| pinned)
    }

    /// Pin one version slot `<vibedeps_root>/<pkg_dir>/<version>` under `project`,
    /// crossing at most one trusted boundary (`vibedeps` root OR `<version>` slot).
    ///
    /// ```
    /// use vibe_safefs::{Project, TrustedVibedepsPolicy};
    /// let dir = tempfile::tempdir().unwrap();
    /// std::fs::create_dir_all(dir.path().join("vibevm/vibedeps/org.demo.pkg/1.0.0")).unwrap();
    /// let project = Project::open(dir.path()).unwrap();
    /// let slot = TrustedVibedepsPolicy::strict()
    ///     .open_vibedeps_slot(&project, &["vibevm", "vibedeps"], "org.demo.pkg", "1.0.0")
    ///     .unwrap();
    /// assert_eq!(slot.path(), dir.path().join("vibevm/vibedeps/org.demo.pkg/1.0.0"));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
    pub fn open_vibedeps_slot(
        &self,
        project: &Project,
        vibedeps_root_components: &[&str],
        pkg_dir: &str,
        version: &str,
    ) -> Result<Pinned, TrustedBoundaryError> {
        validate_component(project.root_path(), pkg_dir)?;
        validate_component(project.root_path(), version)?;
        let (deps_root, crossed) =
            self.open_vibedeps_root_tracked(project, vibedeps_root_components)?;
        let pkg_pinned = self.open_strict_child(&deps_root, pkg_dir)?;
        if crossed {
            return self.open_strict_child(&pkg_pinned, version);
        }
        self.open_boundary_child(&pkg_pinned, version, true)
            .map(|(pinned, _)| pinned)
    }

    /// Pin a slot from a forward-slashed workspace-relative path (`vibevm/vibedeps/<pkg>/<ver>`).
    ///
    /// ```
    /// use vibe_safefs::{Project, TrustedVibedepsPolicy};
    /// let dir = tempfile::tempdir().unwrap();
    /// std::fs::create_dir_all(dir.path().join("vibevm/vibedeps/org.demo.pkg/1.0.0")).unwrap();
    /// let project = Project::open(dir.path()).unwrap();
    /// let slot = TrustedVibedepsPolicy::strict()
    ///     .open_slot_relative(&project, "vibevm/vibedeps/org.demo.pkg/1.0.0")
    ///     .unwrap();
    /// assert_eq!(slot.path(), dir.path().join("vibevm/vibedeps/org.demo.pkg/1.0.0"));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
    pub fn open_slot_relative(
        &self,
        project: &Project,
        slot_relative: &str,
    ) -> Result<Pinned, TrustedBoundaryError> {
        if slot_relative.contains('\\') || slot_relative.starts_with('/') {
            return Err(TrustedBoundaryError::InvalidPath {
                path: PathBuf::from(slot_relative),
                reason: "slot path must be forward-slashed and relative".to_owned(),
            });
        }
        let parts: Vec<&str> = slot_relative.split('/').collect();
        if parts.len() < 3 || parts.iter().any(|p| p.is_empty()) {
            return Err(TrustedBoundaryError::InvalidPath {
                path: PathBuf::from(slot_relative),
                reason: "expected `<vibedeps_root>/<pkg>/<version>`".to_owned(),
            });
        }
        let split = parts.len() - 2;
        self.open_vibedeps_slot(project, &parts[..split], parts[split], parts[split + 1])
    }

    fn open_vibedeps_root_tracked(
        &self,
        project: &Project,
        components: &[&str],
    ) -> Result<(Pinned, bool), TrustedBoundaryError> {
        let Some((boundary, prefix)) = components.split_last() else {
            return Err(TrustedBoundaryError::InvalidPath {
                path: project.root_path().to_path_buf(),
                reason: "vibedeps root component list must not be empty".to_owned(),
            });
        };
        for comp in components {
            validate_component(project.root_path(), comp)?;
        }
        let mut current = project
            .root_dir()
            .map_err(|err| TrustedBoundaryError::Capability {
                path: project.root_path().to_path_buf(),
                reason: err.to_string(),
            })?;
        for comp in prefix {
            current = self.open_strict_child(&current, comp)?;
        }
        self.open_boundary_child(&current, boundary, false)
    }

    fn open_strict_child(
        &self,
        parent: &Pinned,
        name: &str,
    ) -> Result<Pinned, TrustedBoundaryError> {
        let logical = parent.join(name);
        match parent.dir.open_dir_nofollow(name) {
            Ok(dir) => Ok(Pinned { dir, path: logical }),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                Err(TrustedBoundaryError::NotFound { path: logical })
            }
            Err(open_err) => match parent.dir.symlink_metadata(name) {
                Ok(meta) if meta.file_type().is_symlink() => Err(if self.is_strict() {
                    TrustedBoundaryError::StrictNoFollow { path: logical }
                } else {
                    TrustedBoundaryError::DisallowedBoundaryComponent { path: logical }
                }),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    Err(TrustedBoundaryError::NotFound { path: logical })
                }
                _ => Err(TrustedBoundaryError::Io {
                    path: logical,
                    source: open_err,
                }),
            },
        }
    }

    fn open_boundary_child(
        &self,
        parent: &Pinned,
        name: &str,
        strict_descendant: bool,
    ) -> Result<(Pinned, bool), TrustedBoundaryError> {
        let logical = parent.join(name);
        match parent.dir.open_dir_nofollow(name) {
            Ok(dir) => Ok((Pinned { dir, path: logical }, false)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                Err(TrustedBoundaryError::NotFound { path: logical })
            }
            Err(open_err) => {
                let meta = match parent.dir.symlink_metadata(name) {
                    Ok(meta) => meta,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        return Err(TrustedBoundaryError::NotFound { path: logical });
                    }
                    Err(_) => {
                        return Err(TrustedBoundaryError::Io {
                            path: logical,
                            source: open_err,
                        });
                    }
                };
                if !meta.file_type().is_symlink() {
                    return Err(TrustedBoundaryError::Io {
                        path: logical,
                        source: open_err,
                    });
                }
                if self.is_strict() {
                    return Err(TrustedBoundaryError::StrictNoFollow { path: logical });
                }
                let raw = parent.dir.read_link_contents(name).map_err(|source| {
                    TrustedBoundaryError::Io {
                        path: logical.clone(),
                        source,
                    }
                })?;
                let norm = normalise_reparse_prefix(raw.clone());
                let candidate = if norm.is_absolute() {
                    norm
                } else {
                    parent.path().join(norm)
                };
                let canon = fs::canonicalize(&candidate).map_err(|_| {
                    TrustedBoundaryError::UntrustedTarget {
                        link: logical.clone(),
                        target: candidate,
                    }
                })?;
                if !canon.is_dir() || !self.canonical_target_is_trusted(&canon, strict_descendant) {
                    return Err(TrustedBoundaryError::UntrustedTarget {
                        link: logical,
                        target: canon,
                    });
                }
                let pinned = open_canonical_dir_nofollow(&canon)?;
                let recheck = parent.dir.read_link_contents(name).map_err(|source| {
                    TrustedBoundaryError::Io {
                        path: logical.clone(),
                        source,
                    }
                })?;
                if recheck != raw {
                    return Err(TrustedBoundaryError::Capability {
                        path: logical,
                        reason: "boundary symlink changed while pinning target capability"
                            .to_owned(),
                    });
                }
                Ok((pinned, true))
            }
        }
    }

    fn canonical_target_is_trusted(&self, canon_target: &Path, strict_descendant: bool) -> bool {
        self.trusted_roots.iter().any(|root| {
            let Ok(canon_root) = fs::canonicalize(root) else {
                return false;
            };
            canon_root.is_dir()
                && canon_target.starts_with(&canon_root)
                && (!strict_descendant || canon_target != canon_root)
        })
    }
}

fn validate_component(base: &Path, component: &str) -> Result<(), TrustedBoundaryError> {
    ensure_safe_component(component).map_err(|err| TrustedBoundaryError::InvalidPath {
        path: base.join(component),
        reason: err.to_string(),
    })
}

fn open_canonical_dir_nofollow(canon_dir: &Path) -> Result<Pinned, TrustedBoundaryError> {
    let cap_err = |err: anyhow::Error| TrustedBoundaryError::Capability {
        path: canon_dir.to_path_buf(),
        reason: err.to_string(),
    };
    let (anchor, components) = absolute_parts(canon_dir).map_err(cap_err)?;
    let mut current = open_anchor(&anchor).map_err(cap_err)?;
    for comp in &components {
        current = current.open_child(comp).map_err(cap_err)?;
    }
    Ok(current)
}

fn normalise_reparse_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    for prefix in [r"\\?\", r"\??\"] {
        if let Some(rest) = text.strip_prefix(prefix)
            && !rest.starts_with("UNC\\")
        {
            return PathBuf::from(rest.to_owned());
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
    fn strict_and_trusted_boundaries_enforce_containment_and_inner_nofollow() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        let trusted = tmp.path().join("trusted");
        let untrusted = tmp.path().join("untrusted");
        let cas_slot = trusted.join("org.demo.pkg/1.0.0/0123456789abcdef");
        let evil_slot = untrusted.join("org.evil.pkg/1.0.0/fedcba9876543210");
        let secret = tmp.path().join("secret.txt");
        fs::create_dir_all(&cas_slot).unwrap();
        fs::create_dir_all(&evil_slot).unwrap();
        fs::write(&secret, b"secret").unwrap();
        fs::write(cas_slot.join("guide.md"), b"trusted").unwrap();
        std::os::unix::fs::symlink(&secret, cas_slot.join("escape.md")).unwrap();

        fs::create_dir_all(ws.join("vibevm/vibedeps/org.demo.pkg")).unwrap();
        fs::create_dir_all(ws.join("vibevm/vibedeps/org.evil.pkg")).unwrap();
        std::os::unix::fs::symlink(&cas_slot, ws.join("vibevm/vibedeps/org.demo.pkg/1.0.0"))
            .unwrap();
        std::os::unix::fs::symlink(&evil_slot, ws.join("vibevm/vibedeps/org.evil.pkg/1.0.0"))
            .unwrap();

        let project = Project::open(&ws).unwrap();
        let strict_err = TrustedVibedepsPolicy::strict()
            .open_slot_relative(&project, "vibevm/vibedeps/org.demo.pkg/1.0.0")
            .unwrap_err();
        assert!(matches!(
            strict_err,
            TrustedBoundaryError::StrictNoFollow { .. }
        ));
        assert!(
            strict_err
                .to_string()
                .contains("PROP-072#SOURCE-INSTALLED-READ-LAW")
        );

        let policy = TrustedVibedepsPolicy::with_trusted_roots(vec![trusted]);
        let slot = policy
            .open_slot_relative(&project, "vibevm/vibedeps/org.demo.pkg/1.0.0")
            .unwrap();
        assert_eq!(
            project.read_source_bytes_in(&slot, "guide.md").unwrap(),
            Some(b"trusted".to_vec())
        );
        assert!(project.read_source_bytes_in(&slot, "escape.md").is_err());

        let evil_err = policy
            .open_slot_relative(&project, "vibevm/vibedeps/org.evil.pkg/1.0.0")
            .unwrap_err();
        assert!(matches!(
            evil_err,
            TrustedBoundaryError::UntrustedTarget { .. }
        ));
        assert!(
            evil_err
                .to_string()
                .contains("PROP-072#SOURCE-INSTALLED-READ-LAW")
        );
    }

    #[cfg(unix)]
    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
    fn whole_root_symlink_allows_real_slots_and_refuses_double_hop() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        let shared = tmp.path().join("shared");
        let cas = tmp.path().join("cas");
        fs::create_dir_all(shared.join("org.demo.pkg/1.0.0")).unwrap();
        fs::write(shared.join("org.demo.pkg/1.0.0/guide.md"), b"ok").unwrap();
        fs::create_dir_all(&cas).unwrap();
        fs::create_dir_all(shared.join("org.hop.pkg")).unwrap();
        std::os::unix::fs::symlink(&cas, shared.join("org.hop.pkg/1.0.0")).unwrap();
        fs::create_dir_all(ws.join("vibevm")).unwrap();
        std::os::unix::fs::symlink(&shared, ws.join("vibevm/vibedeps")).unwrap();

        let project = Project::open(&ws).unwrap();
        let policy = TrustedVibedepsPolicy::with_trusted_roots(vec![shared, cas]);
        let slot = policy
            .open_slot_relative(&project, "vibevm/vibedeps/org.demo.pkg/1.0.0")
            .unwrap();
        assert_eq!(
            project.read_source_bytes_in(&slot, "guide.md").unwrap(),
            Some(b"ok".to_vec())
        );

        let err = policy
            .open_slot_relative(&project, "vibevm/vibedeps/org.hop.pkg/1.0.0")
            .unwrap_err();
        assert!(matches!(
            err,
            TrustedBoundaryError::DisallowedBoundaryComponent { .. }
        ));
    }
}
