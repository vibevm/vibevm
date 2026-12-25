#![deny(unsafe_code)]
use super::grant::*;
use Error::*;
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, Weak},
    time::Instant,
};
type Locks = HashMap<PathBuf, Weak<Mutex<()>>>;
static LOCKS: LazyLock<Mutex<Locks>> = LazyLock::new(Default::default);
impl Grants {
    pub fn write(&self, id: Id, s: &Scope, p: &Path, text: &str) -> Result<Info, Error> {
        let prior = self.checked(id, s, p)?;
        if text.len() > TEXT {
            return Err(TooLarge);
        }
        if prior.info.binary || text.contains('\0') {
            return Err(Binary);
        }
        let lock = {
            let mut locks = LOCKS.lock().map_err(|_| Io)?;
            locks.retain(|_, w| w.strong_count() > 0);
            let lock = locks.get(p).and_then(Weak::upgrade).unwrap_or_default();
            locks.insert(p.into(), Arc::downgrade(&lock));
            lock
        };
        let _held = lock.lock().map_err(|_| Io)?;
        let mut source = prior.reopen()?;
        prior.verify(&mut source)?;
        let perms = source.metadata()?.permissions();
        drop(source);
        let mut tmp = tempfile::NamedTempFile::new_in(p.parent().ok_or(Mismatch)?)?;
        tmp.write_all(text.as_bytes())?;
        tmp.as_file().set_permissions(perms)?;
        tmp.as_file().sync_all()?;
        let mut map = self.entries.lock().map_err(|_| Io)?;
        let current = map
            .get_mut(&id)
            .filter(|g| g.expires > Instant::now())
            .ok_or(Expired)?;
        if prior.stamp != current.stamp {
            return Err(Stale);
        }
        {
            let mut check = prior.reopen()?;
            prior.verify(&mut check)?;
        }
        let committed = tmp.persist(p).map_err(|_| Io)?;
        let updated = Grant::capture(s.clone(), p.into(), id)?;
        updated.fresh(&committed)?;
        if updated.verify(&mut updated.reopen()?)? != text.as_bytes() {
            return Err(Stale);
        }
        *current = updated;
        Ok(current.info.clone())
    }
}
