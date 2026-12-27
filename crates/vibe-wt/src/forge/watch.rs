#![deny(unsafe_code)]
//! Host-local subscriptions. Commit transitions before dispatching them to the UI.
use super::{
    ci::{Check, Rollup},
    workflow::State,
    workspace::Snapshot,
};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub repository: String,
    pub number: u64,
    pub head: String,
}
impl From<&Snapshot> for Key {
    fn from(s: &Snapshot) -> Self {
        Self {
            repository: s.repository.clone(),
            number: s.review.number,
            head: s.review.checks.head.clone(),
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Transition {
    Passed(Key),
    Failed(Key),
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
struct Watch {
    key: Key,
    pending: bool,
}

fn update<T>(dir: &Path, change: impl FnOnce(&mut Vec<Watch>) -> T) -> io::Result<T> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir)?;
    if !dir.symlink_metadata()?.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let lock = options
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(dir.join("watches.lock"))?;
    lock.try_lock().map_err(io::Error::other)?;
    let path = dir.join("watches.json");
    let mut rows: Vec<Watch> = match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.len() <= 1024 * 1024 => {
            serde_json::from_slice(&fs::read(&path)?)?
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
        _ => return Err(io::ErrorKind::InvalidData.into()),
    };
    let old = rows.clone();
    let result = change(&mut rows);
    if old != rows {
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, &rows)?;
        if file.as_file().metadata()?.len() > 1024 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
    }
    Ok(result)
}

pub fn toggle(dir: &Path, s: &Snapshot) -> io::Result<bool> {
    let key = Key::from(s);
    if s.review.state == State::Merged || !super::oid(&key.head) || key.number == 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    update(dir, |rows| {
        if let Some(i) = rows.iter().position(|w| w.key == key) {
            rows.swap_remove(i);
            false
        } else {
            rows.push(Watch {
                key,
                pending: matches!(s.review.checks.state(), Check::Running | Check::Queued),
            });
            true
        }
    })
}

pub fn observe(dir: &Path, s: &Snapshot) -> io::Result<(bool, Option<Transition>)> {
    let key = Key::from(s);
    if !dir.join("watches.json").try_exists()? {
        return Ok((false, None));
    }
    update(dir, |rows| {
        let Some(i) = rows.iter().position(|w| w.key == key) else {
            return (false, None);
        };
        if s.cached_age.is_some() {
            return (true, None);
        }
        if s.review.state == State::Merged {
            rows.swap_remove(i);
            return (false, None);
        }
        (true, rows[i].advance(&s.review.checks))
    })
}
impl Watch {
    fn advance(&mut self, checks: &Rollup) -> Option<Transition> {
        match checks.state() {
            Check::Queued | Check::Running => self.pending = true,
            state @ (Check::Passed | Check::Failed) if self.pending => {
                self.pending = false;
                return Some(if state == Check::Passed {
                    Transition::Passed(self.key.clone())
                } else {
                    Transition::Failed(self.key.clone())
                });
            }
            _ => (),
        }
        None
    }
}
#[test]
fn forge_watch_reloads_and_dispatches_once_per_pending_cycle() {
    use crate::cache::observations::ReviewObservation;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut s = Snapshot {
        repository: "github.com/a/r".into(),
        branch: "feat".into(),
        head: "a".repeat(40),
        mr: false,
        cached_age: None,
        details: vec![],
        review: ReviewObservation {
            number: 42,
            title: "test".into(),
            base: "main".into(),
            state: State::Pending,
            excerpt: String::new(),
            checks: Rollup {
                head: "a".repeat(40),
                complete: true,
                checks: vec![Check::Queued],
            },
        },
    };
    let key = Key::from(&s);
    assert!(toggle(path, &s).unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            path.join("watches.json")
                .metadata()
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
    }
    s.review.checks.checks = vec![Check::Passed];
    s.review.checks.complete = false;
    assert_eq!(observe(path, &s).unwrap(), (true, None));
    s.review.checks.complete = true;
    s.review.checks.head = "b".repeat(40);
    assert_eq!(observe(path, &s).unwrap(), (false, None));
    s.review.checks.head = key.head.clone();
    s.cached_age = Some(4);
    assert_eq!(observe(path, &s).unwrap(), (true, None));
    s.cached_age = None;
    assert_eq!(
        observe(path, &s).unwrap(),
        (true, Some(Transition::Passed(key.clone())))
    );
    assert_eq!(observe(path, &s).unwrap(), (true, None));
    s.review.checks.checks = vec![Check::Running];
    assert_eq!(observe(path, &s).unwrap(), (true, None));
    s.review.checks.checks = vec![Check::Failed];
    assert_eq!(
        observe(path, &s).unwrap(),
        (true, Some(Transition::Failed(key)))
    );
    s.review.state = State::Merged;
    assert_eq!(observe(path, &s).unwrap(), (false, None));
    s.review.state = State::Ready;
    assert_eq!(observe(path, &s).unwrap(), (false, None));
}
