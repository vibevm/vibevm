#![deny(unsafe_code)]
use super::*;
use crate::{RepoContext, ops_remove::gates::verify_ownership_backlink};
/// Bound to a single registered preparation. Call under the project's checkout mutation fence.
pub struct Prepared<'a> {
    pub repo: &'a RepoContext,
    pub root: &'a Path,
    pub owner: &'a Owner,
}
impl Prepared<'_> {
    fn verify(&self, e: &Entry) -> Result<PathBuf, Miss> {
        let (path, marker, _) = self.owner.paths(self.root).map_err(|_| Miss::Failed)?;
        if path != e.path || identity(&path).ok().as_ref() != Some(&self.owner.identity) {
            return Err(Miss::Failed);
        }
        let admin = verify_ownership_backlink(self.repo, &path)
            .map_err(|_| Miss::Failed)?
            .wt_admin_dir;
        for file in [marker.clone(), admin.join("vwt-preparation-identity")] {
            if !file
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() < 65536)
                || fs::read(file)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Owner>(&b).ok())
                    .as_ref()
                    != Some(self.owner)
            {
                return Err(Miss::Failed);
            }
        }
        let inventory = self.repo.list_worktrees().map_err(|_| Miss::Failed)?;
        if !inventory.iter().any(|w| {
            w.path == path
                && w.is_detached
                && w.head.as_ref() == Some(&e.head)
                && w.lock_reason
                    .as_deref()
                    .is_some_and(|s| self.owner.owns_lock(s))
        }) || inventory
            .iter()
            .any(|w| w.path != path && w.path.starts_with(&path))
        {
            return Err(Miss::Failed);
        }
        if !self
            .repo
            .git_checked(&path, &["status", "--porcelain", "--ignored"])
            .map_err(|_| Miss::Failed)?
            .is_empty()
        {
            return Err(Miss::Failed);
        }
        Ok(marker)
    }
    fn finalize(&self, e: &Entry, target: Option<(&str, &str)>) -> Result<(), Miss> {
        let marker = self.verify(e)?;
        let path = e.path.to_str().ok_or(Miss::Failed)?;
        let cwd = &self.repo.git_common_dir;
        self.repo
            .git_checked(cwd, &["worktree", "unlock", "--", path])
            .map_err(|_| Miss::Failed)?;
        let result = if let Some((branch, oid)) = target {
            self.repo
                .git_checked(
                    &e.path,
                    &[
                        "-c",
                        "core.hooksPath=/dev/null",
                        "checkout",
                        "--no-guess",
                        branch,
                    ],
                )
                .and_then(|_| self.repo.git_checked(&e.path, &["rev-parse", "HEAD"]))
                .map(|head| head == oid)
        } else {
            self.repo
                .git_checked(cwd, &["worktree", "remove", "--", path])
                .map(|_| true)
        };
        if !matches!(result, Ok(true)) {
            let _ = self.repo.git_checked(
                cwd,
                &[
                    "worktree",
                    "lock",
                    "--reason",
                    &self.owner.reason(),
                    "--",
                    path,
                ],
            );
            return Err(Miss::Failed);
        }
        fs::remove_file(marker).map_err(|_| Miss::Failed)?;
        Ok(())
    }
    pub fn evict(&self, pool: &Pool, key: &str) -> Result<(), Miss> {
        let e = pool.evict(key).ok_or(Miss::NotArmed)?;
        self.finalize(&e, None)
    }
    pub fn claim(
        &self,
        pool: &Pool,
        key: &str,
        branch: &str,
        now: u64,
    ) -> Result<(Entry, Reset), Miss> {
        let cwd = &self.repo.git_common_dir;
        crate::git::validate_branch_name(branch).map_err(|_| Miss::Failed)?;
        let oid = self
            .repo
            .git_checked(
                cwd,
                &[
                    "rev-parse",
                    "--verify",
                    &format!("refs/heads/{branch}^{{commit}}"),
                ],
            )
            .map_err(|_| Miss::Failed)?;
        let onbranch = self
            .repo
            .git_checked(cwd, &["config", "--name-only", "--list"])
            .map_err(|_| Miss::Failed)?
            .lines()
            .any(|k| k.to_ascii_lowercase().starts_with("includeif.onbranch:"));
        pool.claim(
            key,
            branch,
            &oid,
            now,
            onbranch,
            |e, _| self.finalize(e, Some((branch, &oid))),
            |e| {
                let _ = self.finalize(&e, None);
            },
        )
    }
}
