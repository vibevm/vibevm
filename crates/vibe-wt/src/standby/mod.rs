#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Miss {
    Full,
    Ineligible,
    BranchConfig,
    NotArmed,
    Failed,
    Aborted,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Reset {
    None,
    BaseMoved,
    Retargeted,
}
#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub base: String,
    pub head: String,
    started: u64,
    ready: Option<u64>,
}
impl Entry {
    fn expired(&self, now: u64) -> bool {
        match self.ready {
            Some(t) => now.saturating_sub(t) >= 300_000,
            None => now.saturating_sub(self.started) >= 14_400_000,
        }
    }
}
#[derive(Default)]
pub struct Pool(Mutex<HashMap<String, Entry>>);
impl Pool {
    pub fn reserve(
        &self,
        repo: String,
        path: PathBuf,
        base: String,
        now: u64,
        local_git: bool,
        onbranch: bool,
    ) -> Result<(), Miss> {
        if !local_git {
            return Err(Miss::Ineligible);
        }
        if onbranch {
            return Err(Miss::BranchConfig);
        }
        let mut entries = self.0.lock().unwrap();
        if entries.len() >= 3 || entries.contains_key(&repo) {
            return Err(Miss::Full);
        }
        entries.insert(
            repo,
            Entry {
                path,
                base,
                head: String::new(),
                started: now,
                ready: None,
            },
        );
        Ok(())
    }
    pub fn ready(&self, repo: &str, path: &Path, head: String, now: u64) -> Result<(), Miss> {
        let mut entries = self.0.lock().unwrap();
        let e = entries
            .get_mut(repo)
            .filter(|e| e.path == path && e.ready.is_none())
            .ok_or(Miss::Aborted)?;
        if e.expired(now) {
            return Err(Miss::Failed);
        }
        e.ready = Some(now);
        e.head = head;
        Ok(())
    }
    pub fn evict(&self, repo: &str) -> Option<Entry> {
        self.0.lock().unwrap().remove(repo)
    }
    pub fn expire(&self, now: u64) -> Vec<Entry> {
        self.0
            .lock()
            .unwrap()
            .extract_if(|_, e| e.expired(now))
            .map(|(_, e)| e)
            .collect()
    }
    pub fn claim(
        &self,
        repo: &str,
        base: &str,
        head: &str,
        now: u64,
        onbranch: bool,
        finalize: impl FnOnce(&Entry, &Reset) -> Result<(), Miss>,
        discard: impl FnOnce(Entry),
    ) -> Result<(Entry, Reset), Miss> {
        let e = {
            let mut entries = self.0.lock().unwrap();
            if !entries.get(repo).is_some_and(|e| e.ready.is_some()) {
                return Err(Miss::NotArmed);
            }
            entries.remove(repo).unwrap()
        };
        let reset = if e.base != base {
            Reset::Retargeted
        } else if e.head != head {
            Reset::BaseMoved
        } else {
            Reset::None
        };
        let result = if e.expired(now) {
            Err(Miss::NotArmed)
        } else if onbranch {
            Err(Miss::BranchConfig)
        } else {
            finalize(&e, &reset)
        };
        match result {
            Err(err) => {
                discard(e);
                Err(err)
            }
            Ok(()) => Ok((e, reset)),
        }
    }
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Owner {
    pub machine: String,
    pub session: String,
    pub pid: u32,
    pub uuid: String,
    pub identity: String,
}
pub fn identity(path: &Path) -> io::Result<String> {
    let (volume, file) = crate::ops_trash::dir_identity_nofollow(path).map_err(io::Error::other)?;
    Ok(format!("{volume}:{file}"))
}
impl Owner {
    pub fn checkout(&self, root: &Path) -> io::Result<PathBuf> {
        self.paths(root).map(|p| p.0)
    }
    pub fn owns_lock(&self, reason: &str) -> bool {
        reason == self.reason()
    }

    pub fn reason(&self) -> String {
        format!("vwt-prep-v1:{}:{}:{}", self.pid, self.session, self.machine)
    }
    fn paths(&self, root: &Path) -> io::Result<(PathBuf, PathBuf, PathBuf)> {
        let uuid = self.uuid.as_bytes();
        if uuid.len() != 36
            || uuid[14] != b'4'
            || !matches!(uuid[19], b'8' | b'9' | b'a' | b'b')
            || !uuid.iter().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    *b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            })
            || self.identity.is_empty()
            || self.pid == 0
            || self.machine.is_empty()
            || self.session.is_empty()
        {
            return Err(io::Error::other("invalid preparation identity"));
        }
        let stage = root.join(".vwt-preparations");
        if identity(&stage).is_err() {
            return Err(io::Error::other("unsafe staging directory"));
        }
        let key = format!("{}-{}", self.pid, self.uuid);
        Ok((
            stage.join(&key),
            stage.join(format!("{key}.json")),
            stage.join(format!("{key}.quarantine")),
        ))
    }
    pub fn publish(&self, root: &Path, admin: &Path) -> io::Result<()> {
        let (path, marker, _) = self.paths(root)?;
        if identity(&path)? != self.identity {
            return Err(io::Error::other("unsafe preparation"));
        }
        for file in [admin.join("vwt-preparation-identity"), marker] {
            let f = fs::File::create_new(file)?;
            serde_json::to_writer(&f, self)?;
            f.sync_all()?;
        }
        Ok(())
    }
    /// Identity and Git inventory must be re-read under the host's checkout mutation fence.
    pub fn reclaim(
        &self,
        root: &Path,
        machine: &str,
        dead: impl FnOnce(u32) -> bool,
        protected: impl Fn(&Path) -> io::Result<bool>,
    ) -> io::Result<bool> {
        if self.machine != machine || !dead(self.pid) {
            return Ok(false);
        }
        let (path, marker, q) = self.paths(root)?;
        if !marker.symlink_metadata()?.is_file()
            || serde_json::from_slice::<Self>(&fs::read(&marker)?)? != *self
        {
            return Ok(false);
        }
        let verify = |path: &Path| -> io::Result<bool> {
            Ok(path.symlink_metadata()?.is_dir()
                && identity(path)? == self.identity
                && !protected(path)?)
        };
        if !q.try_exists()? {
            if fs::symlink_metadata(&q).is_ok() {
                return Ok(false);
            }
            if !verify(&path)? {
                return Ok(false);
            }
            fs::rename(&path, &q)?;
        }
        if !verify(&q)? {
            return Ok(false);
        }
        fs::remove_dir_all(q)?;
        fs::remove_file(marker)?;
        Ok(true)
    }
}

mod git;
pub use git::Prepared;
