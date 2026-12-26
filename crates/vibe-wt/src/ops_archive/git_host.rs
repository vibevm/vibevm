#![deny(unsafe_code)]
use super::*;
use crate::{
    RepoContext,
    ops_remove::{RemoveOptions, check_all_six_gates},
    recipe::{LIMIT, digest, storage},
    standby::identity,
};
use std::{fs::File, path::Path};
fn err(e: impl std::fmt::Display) -> Error {
    Error::Host(e.to_string())
}
#[derive(Serialize, Deserialize)]
struct State {
    key: Workspace,
    archived: Option<Record>,
    activity: Option<u64>,
}
/// Bind the checkout identity before confirmation. Hooks and notifications belong to the owning host.
pub struct GitHost<'a> {
    repo: &'a RepoContext,
    key: Workspace,
    state: PathBuf,
    path: PathBuf,
    expected: Option<String>,
    pub pending: &'a dyn Fn(&Path) -> bool,
    pub hook: &'a dyn Fn(&Record, bool) -> Result<(), Error>,
    pub created: &'a dyn Fn(&Record),
}
impl<'a> GitHost<'a> {
    pub fn bind(repo: &'a RepoContext, key: Workspace, path: &Path) -> Result<Self, Error> {
        let state = repo.git_common_dir.join("vwt/archive").join(format!(
            "{}.json",
            digest(&serde_json::to_vec(&key).map_err(err)?)
        ));
        let expected = if path.try_exists().map_err(err)? {
            Some(identity(path).map_err(err)?)
        } else {
            None
        };
        let host = Self {
            repo,
            key,
            state,
            path: path.into(),
            expected,
            pending: &|_| false,
            hook: &|_, _| Ok(()),
            created: &|_| {},
        };
        if host.expected.is_some() && host.listed()?.iter().any(|w| w.path == path && !w.is_bare) {
            let _lock = storage::lock(&host.state).map_err(err)?;
            if storage::read(&host.state, LIMIT).map_err(err)?.is_none() {
                host.write(None, None, None)?;
            }
        }
        Ok(host)
    }
    fn listed(&self) -> Result<Vec<crate::git::WorktreeInfo>, Error> {
        self.repo.list_worktrees().map_err(err)
    }
    fn read(&self) -> Result<(String, State), Error> {
        let raw = storage::read(&self.state, LIMIT)
            .map_err(err)?
            .ok_or(Error::Deleted)?;
        let s: State = serde_json::from_str(&raw).map_err(err)?;
        if s.key != self.key {
            return Err(Error::WrongHost);
        }
        Ok((raw, s))
    }
    fn write(
        &self,
        old: Option<&str>,
        archived: Option<Record>,
        activity: Option<u64>,
    ) -> Result<(), Error> {
        let raw = serde_json::to_string(&State {
            key: self.key.clone(),
            archived,
            activity,
        })
        .map_err(err)?;
        storage::atomic(&self.state, &raw, true, old, LIMIT).map_err(err)
    }
    fn vacant(&self) -> Result<(), Error> {
        if !matches!(self.path.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
            || self.listed()?.iter().any(|w| w.path == self.path)
        {
            return Err(Error::Replacement);
        }
        Ok(())
    }
    fn verify(&self, r: &Record) -> Result<(), Error> {
        if self.path != r.path
            || self.expected.as_ref() != Some(&identity(&r.path).map_err(err)?)
            || !self.listed()?.iter().any(|w| {
                w.path == r.path
                    && w.branch.as_ref() == Some(&r.branch)
                    && w.head.as_ref() == Some(&r.head)
            })
        {
            return Err(Error::Replacement);
        }
        Ok(())
    }
    fn git(&self, r: &Record, verb: &str) -> Result<(), Error> {
        let path = r.path.to_str().ok_or(Error::Replacement)?;
        let mut args = vec!["worktree", verb, "--", path];
        if verb == "add" {
            args.push(&r.branch)
        }
        self.repo
            .git_checked(&self.repo.git_common_dir, &args)
            .map_err(err)?;
        Ok(())
    }
}
impl Host for GitHost<'_> {
    type Fence = File;
    fn tracked_here(&self, k: &Workspace) -> bool {
        k == &self.key && self.repo.git_common_dir.is_dir()
    }
    fn record(&self, _: &Workspace) -> Result<Option<Record>, Error> {
        Ok(self.read()?.1.archived)
    }
    fn mark(&self, _: &Workspace, r: Option<&Record>, t: Option<u64>) -> Result<(), Error> {
        let _lock = storage::lock(&self.state).map_err(err)?;
        let (raw, s) = self.read()?;
        self.write(Some(&raw), r.cloned(), t.or(s.activity))
    }
    fn archive_hooks(&self, r: &Record) -> Result<(), Error> {
        self.verify(r)?;
        (self.hook)(r, false)
    }
    fn remove_preserving_branch(&self, r: &Record) -> Result<(), Error> {
        let default = self.repo.default_branch().map_err(err)?;
        check_all_six_gates(
            self.repo,
            &r.path,
            Some(&r.branch),
            &default.branch,
            &RemoveOptions::default(),
            false,
        )
        .map_err(err)?;
        self.verify(r)?;
        self.git(r, "remove")?;
        self.vacant()
    }
    fn pending_removal(&self, r: &Record) -> bool {
        (self.pending)(&r.path)
    }
    fn create_fence(&self, _: &Workspace) -> Result<File, Error> {
        storage::lock(&self.state.with_file_name("project-create")).map_err(err)
    }
    fn checkout_original(&self, r: &Record) -> Result<(), Error> {
        if r.path != self.path {
            return Err(Error::Replacement);
        }
        self.vacant()?;
        storage::guard(&r.path).map_err(err)?;
        self.repo
            .git_checked(
                &self.repo.git_common_dir,
                &["show-ref", "--verify", &format!("refs/heads/{}", r.branch)],
            )
            .map_err(err)?;
        self.git(r, "add")
    }
    fn setup(&self, r: &Record) -> Result<(), Error> {
        (self.hook)(r, true)
    }
    fn invalidate_and_notify_created(&self, r: &Record) {
        (self.created)(r)
    }
}
