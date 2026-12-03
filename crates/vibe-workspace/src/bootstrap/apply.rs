specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND");

use super::{preflight::exact_child, *};
use std::{collections::HashMap, rc::Rc};
use vibe_safefs::{BootstrapCreateError, BootstrapCreatedFile, ChildKind, Pinned};

/// A refused publication with both peer collisions and possibly remaining creations.
#[derive(Debug, thiserror::Error)]
#[error("bootstrap target-exists: {}; residual paths: {}", .report.files.iter().filter(|r| r.state == "exists").map(|r| r.target.as_str()).collect::<Vec<_>>().join(", "), .residual_paths.join(", "))]
pub struct BootstrapCollisionResidual {
    /// All copy intents in declaration order, with only external collisions marked.
    pub report: BootstrapReport,
    /// Created or possibly remaining names, relative to the project in creation order.
    pub residual_paths: Vec<String>,
}

enum Owned {
    UnsealedDir,
    #[cfg(windows)]
    Directory(Rc<Pinned>, vibe_safefs::EntryState),
    UnsealedFile(BootstrapCreateError),
    File(Rc<Pinned>, BootstrapCreatedFile),
}
type Journal = Vec<(String, Owned)>;

fn ensure_dir(parent: &Rc<Pinned>, name: &str, path: &str, log: &mut Journal) -> Result<Pinned> {
    #[cfg(not(windows))]
    return parent.bootstrap_ensure_child(name, || log.push((path.into(), Owned::UnsealedDir)));
    #[cfg(windows)]
    match parent.create_child_exclusive_journaled(name) {
        Ok((dir, _)) => {
            let slot = log.len();
            log.push((path.into(), Owned::UnsealedDir));
            log[slot].1 = Owned::Directory(parent.clone(), dir.bootstrap_directory_state()?);
            Ok(dir)
        }
        Err(vibe_safefs::OwnedDirectoryCreateError::NotCreated(e))
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists) =>
        {
            parent.open_child(name)
        }
        Err(e @ vibe_safefs::OwnedDirectoryCreateError::CreatedButUnsealed { .. }) => {
            log.push((path.into(), Owned::UnsealedDir));
            Err(e.into())
        }
        Err(e) => Err(e.into()),
    }
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

struct Publication<'a> {
    project: &'a Project,
    directories: HashMap<String, Rc<Pinned>>,
    identities: Identities,
    log: Journal,
}

impl Publication<'_> {
    fn parent(&mut self, path: &str, target: &Target, create: bool) -> Result<Rc<Pinned>> {
        let mut parent = Rc::new(self.project.root_dir()?);
        let base = path.matches('/').count() - target.absent_parents.len();
        let ends = path.match_indices('/').map(|p| p.0);
        for (i, end) in ends.chain([path.len()]).enumerate() {
            if i == base {
                let expected = target.parent.identity()?;
                ensure!(parent.identity()? == expected, "preflight parent changed");
            }
            if end == path.len() {
                break;
            }
            let prefix = &path[..end];
            let name = split(prefix).1;
            let child = match exact_child(self.project, &parent, name)? {
                Some(ChildKind::Directory) => parent.open_child(name)?,
                None if create && i >= base && !self.directories.contains_key(prefix) => {
                    ensure_dir(&parent, name, prefix, &mut self.log)?
                }
                _ => anyhow::bail!("unsafe bootstrap parent: {prefix}"),
            };
            self.identities.admit_parent(&child, prefix)?;
            let id = child.identity()?;
            let slot = self.directories.entry(prefix.into());
            parent = slot.or_insert_with(|| Rc::new(child)).clone();
            ensure!(parent.identity()? == id, "parent changed: {prefix}");
        }
        Ok(parent)
    }

    fn copy(&mut self, path: &str, target: &Target, bytes: &[u8]) -> Result<()> {
        self.parent(path, target, true)?;
        let parent = self.parent(path, target, false)?;
        let leaf = &target.leaf;
        if exact_child(self.project, &parent, leaf)?.is_some() {
            return Err(BootstrapCreateError::Occupied.into());
        }
        let file = match parent.bootstrap_create_file(leaf) {
            Ok(file) => file,
            Err(e @ BootstrapCreateError::CreatedButUnsealed { .. }) => {
                let cause = anyhow::anyhow!("{e}");
                self.log.push((path.into(), Owned::UnsealedFile(e)));
                return Err(cause);
            }
            Err(e) => return Err(e.into()),
        };
        self.log.push((path.into(), Owned::File(parent, file)));
        if let Some((_, Owned::File(_held, file))) = self.log.last_mut() {
            #[cfg(test)]
            if let Some(n) = super::apply_cases::PREFIX.take() {
                #[cfg(windows)]
                assert!(std::fs::rename(_held.join(leaf), _held.join("moved-file")).is_err());
                file.write_bytes(&bytes[..bytes.len().min(n)])?;
                anyhow::bail!("partial write");
            }
            file.write_bytes(bytes)?;
        }
        Ok(())
    }

    fn rollback(self) -> Vec<String> {
        drop(self.directories);
        let mut residual = Vec::new();
        for (path, owned) in self.log.into_iter().rev() {
            let removed = match owned {
                #[cfg(windows)]
                Owned::File(_, f) => f.dispose().is_ok(),
                #[cfg(windows)]
                Owned::Directory(parent, state) => {
                    #[cfg(test)]
                    super::apply_cases::before_cleanup(&parent, split(&path).1);
                    parent.remove_child_expected(split(&path).1, &state).is_ok()
                }
                #[cfg(windows)]
                Owned::UnsealedFile(e) => e.dispose_unsealed().is_ok(),
                #[cfg(not(windows))]
                Owned::UnsealedFile(_held) => false,
                #[cfg(not(windows))]
                Owned::File(..) => false,
                Owned::UnsealedDir => false,
            };
            if !removed {
                residual.push(path);
            }
        }
        residual.reverse();
        residual
    }
}

fn refuse(report: &mut BootstrapReport) {
    report.outcome = "refused";
    report.code = Some("target-exists");
}

/// Preflight the complete declaration, then copy exclusively from retained bytes.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
)]
pub fn apply(selected: &SelectedWorkspace, package: &str) -> Result<BootstrapReport> {
    let Prepared {
        _project: project,
        _copies: copies,
        mut report,
    } = prepare(selected, package, true)?;
    if report.files.iter().any(|r| r.state == "exists") {
        refuse(&mut report);
        return Ok(report);
    }
    let mut p = Publication {
        project: &project,
        directories: HashMap::new(),
        identities: Identities::default(),
        log: Vec::new(),
    };
    p.identities.admit_parent(&project.root_dir()?, "")?;
    let mut index = 0;
    let result = (|| -> Result<()> {
        let mut files = Vec::new();
        for (i, (target, bytes)) in copies.iter().enumerate() {
            index = i;
            p.copy(&report.files[i].target, target, bytes)?;
            files.push(p.log.len() - 1);
        }
        for (i, k) in files.into_iter().enumerate() {
            index = i;
            let target = &copies[i].0;
            let parent = p.parent(&report.files[i].target, target, false)?;
            if let Owned::File(held, file) = &p.log[k].1 {
                ensure!(held.identity()? == parent.identity()?, "parent changed");
                let name = &target.leaf;
                ensure!(
                    exact_child(&project, held, name)? == Some(ChildKind::Regular)
                        && file.matches_child(held, name)?,
                    "file changed"
                );
            }
        }
        Ok(())
    })();
    if let Err(cause) = result {
        let residual_paths = p.rollback();
        if matches!(cause.downcast_ref(), Some(BootstrapCreateError::Occupied)) {
            report.files[index].state = "exists";
            let mut ids = Identities::default();
            for row in &mut report.files[index + 1..] {
                let observed = ids.target(&project, &row.target, true);
                if observed.is_ok_and(|t| t.exists) {
                    row.state = "exists";
                }
            }
            refuse(&mut report);
            if residual_paths.is_empty() {
                return Ok(report);
            }
            let failure = BootstrapCollisionResidual {
                report,
                residual_paths,
            };
            return Err(failure.into());
        }
        anyhow::bail!(
            "bootstrap failed at {}: {cause:#}; residual paths: {}",
            report.files[index].target,
            residual_paths.join(", ")
        );
    }
    report.outcome = "applied";
    Ok(report)
}
