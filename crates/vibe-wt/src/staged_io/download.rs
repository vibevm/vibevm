#![deny(unsafe_code)]
use super::*;
pub fn sanitize(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_end_matches(['.', ' ']);
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if name.is_empty()
        || matches!(stem.as_str(), "CON" | "AUX" | "NUL" | "PRN")
        || (1..=9).any(|n| stem == format!("COM{n}") || stem == format!("LPT{n}"))
    {
        "download".into()
    } else {
        name.into()
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Policy {
    Selected,
    Unique,
}
struct Download {
    owner: Owner,
    target: PathBuf,
    policy: Policy,
    base: Option<Base>,
    file: NamedTempFile,
    last: Instant,
}
#[derive(Default)]
pub struct Downloads(HashMap<TransferId, Download>);
impl Downloads {
    pub fn start(&mut self, owner: Owner, target: &Path, policy: Policy) -> Result<TransferId> {
        self.expire(Instant::now());
        let dir = target.parent().ok_or(Error::Path)?.canonicalize()?;
        let target = dir.join(target.file_name().ok_or(Error::Path)?);
        let base = match target.symlink_metadata() {
            Ok(m) if !m.is_file() => return Err(Error::Path),
            Ok(_) if matches!(policy, Policy::Selected) => Some(Base::read(&target)?),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => None,
        };
        // A visible prefix avoids inheriting a hidden inode on cloud-backed volumes.
        let file = tempfile::Builder::new()
            .prefix("download-")
            .suffix(".part")
            .tempfile_in(dir)?;
        let id = TransferId::new();
        self.0.insert(
            id,
            Download {
                owner,
                target,
                policy,
                base,
                file,
                last: Instant::now(),
            },
        );
        Ok(id)
    }
    fn owned(&mut self, id: TransferId, owner: &Owner) -> Result<&mut Download> {
        self.expire(Instant::now());
        self.0
            .get_mut(&id)
            .filter(|x| &x.owner == owner)
            .ok_or(Error::Unknown)
    }
    pub fn append(&mut self, id: TransferId, owner: &Owner, data: &[u8]) -> Result<()> {
        let d = self.owned(id, owner)?;
        if let Err(e) = d.file.write_all(data) {
            self.0.remove(&id);
            return Err(e.into());
        }
        d.last = Instant::now();
        Ok(())
    }
    pub fn cancel(&mut self, id: TransferId, owner: &Owner) -> Result<()> {
        self.owned(id, owner)?;
        self.0.remove(&id);
        Ok(())
    }
    pub fn disconnect(&mut self, connection: &str) {
        self.0.retain(|_, d| d.owner.connection != connection)
    }
    pub fn expire(&mut self, now: Instant) {
        self.0
            .retain(|_, d| now.saturating_duration_since(d.last) < Duration::from_secs(1800))
    }
    pub fn save(
        &mut self,
        owner: Owner,
        target: &Path,
        policy: Policy,
        data: &[u8],
    ) -> Result<PathBuf> {
        let id = self.start(owner.clone(), target, policy)?;
        self.append(id, &owner, data)?;
        self.finish(id, &owner)
    }
    pub fn finish(&mut self, id: TransferId, owner: &Owner) -> Result<PathBuf> {
        self.owned(id, owner)?;
        let mut d = self.0.remove(&id).ok_or(Error::Unknown)?;
        d.file.as_file().sync_all()?;
        if let Some(base) = d.base {
            if Base::read(&d.target).ok() != Some(base) {
                return Err(Error::Conflict);
            }
            // Atomic replacement retains the original on rename failure.
            d.file.persist(&d.target).map_err(|e| e.error)?;
            return Ok(d.target);
        }
        let attempts = match d.policy {
            Policy::Selected => 1,
            Policy::Unique => 9,
        };
        for n in 1..=attempts {
            let path = candidate(&d.target, n, Naming::Numbered)?;
            match publish(&mut d.file, &path) {
                Ok(()) => return Ok(path),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(Error::Conflict)
    }
}
fn publish(file: &mut NamedTempFile, path: &Path) -> io::Result<()> {
    match fs::hard_link(file.path(), path) {
        Err(e) if unsupported(&e) => {}
        result => return result,
    }
    file.rewind()?;
    let mut out = File::create_new(path)?;
    let result = (|| -> io::Result<()> {
        let mut buf = vec![0; 1024 * 1024];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                return out.sync_all();
            }
            out.write_all(&buf[..n])?;
        }
    })();
    drop(out);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}
fn unsupported(e: &io::Error) -> bool {
    #[cfg(unix)]
    if e.raw_os_error().is_some_and(|n| {
        [
            libc::EPERM,
            libc::ENOTSUP,
            libc::EOPNOTSUPP,
            libc::ENOSYS,
            libc::EXDEV,
            libc::EMLINK,
        ]
        .contains(&n)
    }) {
        return true;
    }
    #[cfg(windows)]
    if matches!(e.raw_os_error(), Some(1 | 17 | 50 | 1142)) {
        return true;
    }
    e.kind() == io::ErrorKind::Unsupported
}
