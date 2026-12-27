#![deny(unsafe_code)]
use super::*;
#[derive(PartialEq, Serialize)]
pub(crate) struct Head {
    oid: String,
    detached: bool,
}

impl Checkout {
    fn verify(&self, branch: &str) -> WtResult<Head> {
        let repo = RepoContext::discover(&self.source)?;
        let admin = crate::ops_remove::gates::verify_ownership_backlink(&repo, &self.path)?;
        let changed = || {
            invalid(format!(
                "checkout identity changed: {}",
                self.path.display()
            ))
        };
        if stamp(&self.path.join(".git"))? != self.marker {
            return Err(changed());
        }
        let detached = match git(&self.path, None, &["symbolic-ref", "-q", "HEAD"]) {
            Ok(name) if name.trim_ascii_end() == format!("refs/heads/{branch}").as_bytes() => false,
            Err(WtError::Git { code: Some(1), .. }) => true,
            _ => return Err(changed()),
        };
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
        Ok(Head {
            oid: crate::family::transfer::head(&self.path)?,
            detached,
        })
    }

    fn preserve(&self, head: &Head) -> WtResult<()> {
        if !head.detached {
            return Ok(());
        }
        // Only durable shared refs count, never another worktree HEAD or a checkpoint.
        let refs = git(
            &self.path,
            None,
            &[
                "for-each-ref",
                "--contains",
                &head.oid,
                "--count=1",
                "refs/heads/",
                "refs/remotes/",
                "refs/tags/",
            ],
        )?;
        if !refs.is_empty() {
            return Ok(());
        }
        let repo = self
            .source
            .file_name()
            .ok_or_else(|| invalid("missing repository name"))?
            .to_string_lossy()
            .replace(
                |c: char| !c.is_ascii_alphanumeric() && !"-_".contains(c),
                "-",
            );
        let short = git(&self.path, None, &["rev-parse", "--short", &head.oid])?;
        let name = format!(
            "detached-{repo}-{}",
            String::from_utf8_lossy(short.trim_ascii_end())
        );
        git(&self.path, None, &["branch", &name, &head.oid]).map_err(|e| {
            invalid(format!(
                "{e}; unsaved commit in {:?}; recover with git branch {name} {}",
                self.source, head.oid
            ))
        })?;
        Ok(())
    }
}
impl TaskFolder {
    pub(crate) fn verified_heads(&self) -> WtResult<Vec<Head>> {
        self.members
            .iter()
            .map(|m| m.verify(&self.branch))
            .collect()
    }
    /// Called after deletion confirmation. Retain all branches and restore removed members on failure.
    pub fn teardown_companions(&mut self) -> WtResult<()> {
        let heads = self.verified_heads()?;
        self.teardown_verified(&heads)
    }
    pub(crate) fn teardown_verified(&mut self, heads: &[Head]) -> WtResult<()> {
        for (m, head) in self.members.iter().zip(heads) {
            m.preserve(head)?;
        }
        for i in (0..self.members.len()).rev() {
            let m = &self.members[i];
            let result = m.verify(&self.branch).and_then(|current| {
                if current != heads[i] {
                    return Err(invalid("companion HEAD changed"));
                }
                git(
                    &m.source,
                    None,
                    &["worktree", "remove", "--", path_str(&m.path)?],
                )
            });
            if let Err(e) = result {
                let mut recovery = vec![];
                for (old, head) in self.members[i + 1..].iter_mut().zip(&heads[i + 1..]) {
                    let mut args = vec!["-c", "core.hooksPath=/dev/null", "worktree", "add"];
                    if head.detached {
                        args.push("--detach");
                    }
                    args.extend([
                        "--",
                        path_str(&old.path)?,
                        if head.detached {
                            &head.oid
                        } else {
                            &self.branch
                        },
                    ]);
                    if let Ok(marker) =
                        git(&old.source, None, &args).and_then(|_| stamp(&old.path.join(".git")))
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
