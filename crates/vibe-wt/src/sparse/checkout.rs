#![deny(unsafe_code)]
use super::*;
use crate::{RepoContext, ops_remove::gates::verify_ownership_backlink, standby::identity};
use std::cell::OnceCell;
struct Checkout<'a> {
    repo: &'a RepoContext,
    path: &'a Path,
    branch: &'a str,
    base: Option<&'a str>,
    proof: OnceCell<(String, String)>,
}
impl Checkout<'_> {
    fn path(&self) -> WtResult<&str> {
        self.path
            .to_str()
            .ok_or_else(|| invalid("non-UTF8 checkout"))
    }
    fn proof(&self) -> WtResult<(String, String)> {
        verify_ownership_backlink(self.repo, self.path)?;
        Ok((
            identity(self.path).map_err(|e| WtError::io(self.path, e))?,
            self.repo.git_checked(self.path, &["rev-parse", "HEAD"])?,
        ))
    }
}
impl Creation for Checkout<'_> {
    fn add_no_checkout(&self) -> WtResult<()> {
        let path = self.path()?;
        if !self.path.is_absolute()
            || self
                .path
                .try_exists()
                .map_err(|e| WtError::io(self.path, e))?
        {
            return Err(invalid("checkout path not vacant"));
        }
        let cwd = &self.repo.git_common_dir;
        self.repo
            .git_checked(cwd, &["check-ref-format", "--branch", self.branch])?;
        if let Some(base) = self.base {
            let oid = self.repo.git_checked(
                cwd,
                &[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{base}^{{commit}}"),
                ],
            )?;
            self.repo.git_checked(
                cwd,
                &[
                    "worktree",
                    "add",
                    "--no-checkout",
                    "-b",
                    self.branch,
                    "--",
                    path,
                    &oid,
                ],
            )?;
        } else {
            self.repo.git_checked(
                cwd,
                &[
                    "show-ref",
                    "--verify",
                    &format!("refs/heads/{}", self.branch),
                ],
            )?;
            self.repo.git_checked(
                cwd,
                &["worktree", "add", "--no-checkout", "--", path, self.branch],
            )?;
        }
        Ok(())
    }
    fn git(&self, args: &[&str]) -> WtResult<()> {
        if self.proof.get().is_none() {
            let _ = self.proof.set(self.proof()?);
        }
        self.repo.git_checked(self.path, args)?;
        Ok(())
    }
    fn invalidate(&self) {} // detected() reads the live worktree config without a cache.
    fn checkout_and_publish(&self) -> WtResult<()> {
        self.git(&["checkout", "--quiet", self.branch])
    }
    fn rollback(&self, new: bool) -> WtResult<()> {
        let proof = self.proof()?;
        if self.proof.get() != Some(&proof) {
            return Err(invalid("checkout changed"));
        }
        let cwd = &self.repo.git_common_dir;
        self.repo
            .git_checked(cwd, &["worktree", "remove", "--force", "--", self.path()?])?;
        if new
            && !self
                .repo
                .list_worktrees()?
                .iter()
                .any(|w| w.branch.as_deref() == Some(self.branch))
        {
            self.repo.git_checked(
                cwd,
                &[
                    "update-ref",
                    "-d",
                    &format!("refs/heads/{}", self.branch),
                    &proof.1,
                ],
            )?;
        }
        Ok(())
    }
}
/// A base creates a new branch. Without a base, only an existing local branch is eligible.
pub fn create_git(
    repo: &RepoContext,
    path: &Path,
    branch: &str,
    base: Option<&str>,
    dirs: &[String],
) -> Result<(), Failure> {
    create(
        &Checkout {
            repo,
            path,
            branch,
            base,
            proof: OnceCell::new(),
        },
        path,
        base.is_some(),
        dirs,
    )
}
