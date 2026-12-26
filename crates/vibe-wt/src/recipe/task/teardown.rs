#![deny(unsafe_code)]
use super::*;
impl Checkout {
    fn verify(&self, branch: &str) -> WtResult<()> {
        let repo = RepoContext::discover(&self.source)?;
        let admin = crate::ops_remove::gates::verify_ownership_backlink(&repo, &self.path)?;
        if stamp(&self.path.join(".git"))? != self.marker
            || repo.git_checked(&self.path, &["symbolic-ref", "--short", "HEAD"])? != branch
        {
            return Err(invalid(format!(
                "checkout identity changed: {}",
                self.path.display()
            )));
        }
        use crate::ops_remove::gates;
        if gates::is_locked_on_disk(&admin.wt_admin_dir)
            || gates::git_operation_in_progress(&admin.wt_admin_dir).is_some()
            || gates::find_nested_worktree(&self.path, &repo.list_worktrees()?).is_some()
        {
            return Err(invalid(format!("busy companion {}", self.path.display())));
        }
        let modules = admin.wt_admin_dir.join("modules");
        if modules.try_exists().map_err(|e| WtError::io(&modules, e))?
            || git(&self.path, None, &["ls-files", "--stage", "-z"])?
                .split(|b| *b == 0)
                .any(|s| s.starts_with(b"160000 "))
        {
            return Err(invalid(format!(
                "verify submodule work in {}",
                self.path.display()
            )));
        }
        if !git(
            &self.path,
            None,
            &[
                "status",
                "--porcelain",
                "--ignored",
                "--untracked-files=all",
            ],
        )?
        .is_empty()
        {
            return Err(invalid(format!("dirty companion {}", self.path.display())));
        }
        Ok(())
    }
}
impl TaskFolder {
    /// Called after deletion confirmation. Retain all branches and restore removed members on failure.
    pub fn teardown_companions(&mut self) -> WtResult<()> {
        for m in &self.members {
            m.verify(&self.branch)?;
        }
        for i in (0..self.members.len()).rev() {
            let m = &self.members[i];
            let result = m.verify(&self.branch).and_then(|_| {
                git(
                    &m.source,
                    None,
                    &["worktree", "remove", "--", path_str(&m.path)?],
                )
            });
            if let Err(e) = result {
                let mut recovery = vec![];
                for old in &mut self.members[i + 1..] {
                    if let Ok(marker) = git(
                        &old.source,
                        None,
                        &[
                            "-c",
                            "core.hooksPath=/dev/null",
                            "worktree",
                            "add",
                            "--",
                            path_str(&old.path)?,
                            &self.branch,
                        ],
                    )
                    .and_then(|_| stamp(&old.path.join(".git")))
                    {
                        old.marker = marker
                    } else {
                        recovery.push(old.path.clone())
                    }
                }
                if !recovery.is_empty() {
                    return Err(invalid(format!(
                        "{e}; restore retained branches at {recovery:?}"
                    )));
                }
                return Err(e);
            }
        }
        Ok(())
    }
}
/// Link regular loose entries only. Never descend into a nested repository or follow links.
pub fn link_loose(anchor: &Path, root: &Path) -> WtResult<Vec<String>> {
    storage::guard(anchor)?;
    storage::guard(root)?;
    if root.starts_with(anchor) || anchor.starts_with(root) {
        return Err(invalid("overlapping loose folder roots"));
    }
    let mut warnings = vec![];
    let mut pending = vec![PathBuf::new()];
    let mut created = vec![];
    while let Some(rel) = pending.pop() {
        let src = anchor.join(&rel);
        let dst = root.join(&rel);
        storage::guard(&src)?;
        storage::guard(&dst)?;
        if !matches!(src.join(".git").symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
        {
            continue;
        }
        if !rel.as_os_str().is_empty() {
            if fs::create_dir(&dst).is_err() {
                warnings.push(format!("loose directory unavailable: {}", src.display()));
                continue;
            }
            created.push((dst.clone(), crate::standby::identity(&dst).ok()))
        }
        for item in fs::read_dir(&src).map_err(|e| WtError::io(&src, e))? {
            let item = item.map_err(|e| WtError::io(&src, e))?;
            let name = item.file_name();
            if matches!(
                name.to_str(),
                Some(".task-folder.json" | ".vibe" | "node_modules" | ".git")
            ) {
                continue;
            }
            let ty = item.file_type().map_err(|e| WtError::io(item.path(), e))?;
            if ty.is_dir() {
                pending.push(rel.join(name))
            } else if ty.is_file()
                && let Err(e) = fs::hard_link(item.path(), dst.join(name))
            {
                warnings.push(format!(
                    "loose file link unavailable: {}: {e}",
                    item.path().display()
                ));
                if e.kind() == std::io::ErrorKind::CrossesDevices {
                    break;
                }
            }
        }
    }
    for (dir, id) in created.into_iter().rev() {
        if id.is_some() && storage::guard(&dir).is_ok() && crate::standby::identity(&dir).ok() == id
        {
            let _ = fs::remove_dir(dir);
        }
    }
    Ok(warnings)
}
