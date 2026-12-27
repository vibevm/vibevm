#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{Family, digest};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
const MAX: u64 = 8192;

#[derive(Serialize, Deserialize)]
pub(super) struct Record<T> {
    version: u8,
    digest: String,
    pub(super) observed: u64,
    pub(super) value: T,
}

pub(crate) fn bounded(path: &Path, max: u64) -> Option<Vec<u8>> {
    let m = fs::symlink_metadata(path).ok()?;
    if !m.is_file() || m.len() > max {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}
fn read<T: DeserializeOwned>(p: &Path) -> Option<Record<T>> {
    serde_json::from_slice::<Record<T>>(&bounded(p, MAX)?)
        .ok()
        .filter(|r| r.version == 1)
}
fn publish<T: Serialize>(
    path: &Path,
    tmp_prefix: &str,
    key: &str,
    observed: u64,
    value: &T,
) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    let Ok(bytes) = serde_json::to_vec(&Record {
        version: 1,
        digest: key.into(),
        observed,
        value,
    }) else {
        return false;
    };
    if bytes.len() as u64 > MAX || fs::create_dir_all(dir).is_err() {
        return false;
    }
    for i in 0..2 {
        let tmp = dir.join(format!(".{tmp_prefix}{i}.tmp"));
        let mut opts = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let Ok(mut f) = opts.create_new(true).write(true).open(&tmp) else {
            continue;
        };
        let ok = f.write_all(&bytes).is_ok();
        drop(f);
        if ok && fs::rename(&tmp, path).is_ok() {
            return true;
        }
        let _ = fs::remove_file(tmp);
        return false;
    }
    false
}
/// A set-associative cache rooted at a canonical Git common directory. Reads never take locks.
/// ```
/// use vibe_wt::cache::{Cache, Family};
/// let dir=tempfile::tempdir()?;
/// let cache=Cache::new(dir.path());
/// assert!(cache.put(Family::IsAncestor, &[b"base",b"tip"], 10, &true));
/// assert_eq!(cache.get::<bool>(Family::IsAncestor,&[b"base",b"tip"],11),Some((true,1,false)));
/// # Ok::<(),std::io::Error>(())
/// ```
#[derive(Clone)]
pub struct Cache {
    pub(super) root: PathBuf,
}
impl Cache {
    /// Open lazily without creating directories.
    /// ```
    /// let _ = vibe_wt::cache::Cache::new(std::path::Path::new(".git"));
    /// ```
    pub fn new(common: &Path) -> Self {
        Self {
            root: common.join("vwt/cache/v1"),
        }
    }
    /// Read at most eight fixed slots. Returns `(value, age_seconds, stale)`; expired/future records miss.
    /// ```
    /// use vibe_wt::cache::{Cache,Family};
    /// let d=tempfile::tempdir()?;
    /// assert!(Cache::new(d.path()).get::<bool>(Family::SameTree,&[b"a",b"b"],1).is_none());
    /// # Ok::<(),std::io::Error>(())
    /// ```
    pub fn get<T: DeserializeOwned>(
        &self,
        kind: Family,
        key: &[&[u8]],
        now: u64,
    ) -> Option<(T, u64, bool)> {
        let id = digest(key);
        let dir = self.root.join(kind.name()).join(&id[..2]);
        let (fresh, max) = kind.ages(u8::from_str_radix(&id[..2], 16).ok()?);
        (0..8).find_map(|i| {
            let r = read::<T>(&dir.join(format!("{i:02}.json")))?;
            let age = now.checked_sub(r.observed)?;
            (r.digest == id && age <= max).then_some((r.value, age, age >= fresh))
        })
    }
    /// Insert/update one way, preferring an empty slot then the oldest observation.
    /// ```
    /// use vibe_wt::cache::{Cache,Family};
    /// let d=tempfile::tempdir()?;
    /// assert!(Cache::new(d.path()).put(Family::Diffstat,&[b"old",b"new"],3,&(2,1)));
    /// # Ok::<(),std::io::Error>(())
    /// ```
    pub fn put<T: Serialize>(&self, kind: Family, key: &[&[u8]], observed: u64, value: &T) -> bool {
        let id = digest(key);
        let dir = self.root.join(kind.name()).join(&id[..2]);
        let mut choice = None;
        for i in 0..8 {
            let path = dir.join(format!("{i:02}.json"));
            let score = match read::<serde::de::IgnoredAny>(&path) {
                Some(r) if r.digest == id => return publish(&path, "way", &id, observed, value),
                None => (0, 0),
                Some(r) => (1, r.observed),
            };
            if choice.as_ref().is_none_or(|(s, _)| score < *s) {
                choice = Some((score, path));
            }
        }
        choice.is_some_and(|(_, path)| publish(&path, "way", &id, observed, value))
    }
    pub(super) fn snapshot<T: DeserializeOwned>(&self, id: &str) -> Option<Record<T>> {
        read::<T>(
            &self
                .root
                .join("statusline")
                .join(format!("{}.json", &id[..2])),
        )
        .filter(|r| r.digest == id)
    }
    pub(super) fn save_snapshot<T: Serialize>(&self, id: &str, t: u64, value: &T) -> bool {
        publish(
            &self
                .root
                .join("statusline")
                .join(format!("{}.json", &id[..2])),
            &id[..2],
            id,
            t,
            value,
        )
    }
}
