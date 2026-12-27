#![deny(unsafe_code)]
//! Single-file pinned runtime releases. The parent is the trusted host prefix.
use sha2::{Digest, Sha256, Sha512};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};
pub enum Pin {
    Sha256([u8; 32]),
    Sha512([u8; 64]),
}
impl Pin {
    fn verify(&self, data: &[u8]) -> bool {
        match self {
            Self::Sha256(hash) => Sha256::digest(data)[..] == *hash,
            Self::Sha512(hash) => Sha512::digest(data)[..] == *hash,
        }
    }
}
pub fn required(size: u64, archive: bool, members: &[u64]) -> Option<u64> {
    let cap = if !members.is_empty() {
        members.iter().try_fold(size, |n, v| n.checked_add(*v))?
    } else if archive {
        size.checked_mul(4)?
    } else {
        size
    };
    cap.checked_add(256 * 1024 * 1024)
}
static LOCK: Mutex<()> = Mutex::new(());
pub fn publish(
    destination: &Path,
    size: u64,
    free: u64,
    pin: &Pin,
    download: impl FnOnce(u64) -> io::Result<Vec<u8>>,
    validate: impl FnOnce(&Path) -> bool,
) -> io::Result<()> {
    let _guard = LOCK.lock().map_err(|_| io::Error::other("runtime lock"))?;
    let start = Instant::now();
    let parent = destination
        .parent()
        .ok_or_else(|| io::Error::other("invalid destination"))?;
    if size == 0 || required(size, false, &[]).is_none_or(|n| free < n) {
        return Err(io::Error::other("insufficient space"));
    }
    if destination.try_exists()? {
        let existing = destination.join("runtime");
        if !destination.symlink_metadata()?.is_dir()
            || !existing.symlink_metadata()?.is_file()
            || existing.metadata()?.len() != size
            || !pin.verify(&fs::read(&existing)?)
            || !validate(&existing)
        {
            return Err(io::Error::other("runtime drift"));
        }
        return Ok(());
    }
    let data = download(size)?;
    if data.len() as u64 != size || !pin.verify(&data) {
        return Err(io::Error::other("pin mismatch"));
    }
    let stage = tempfile::Builder::new()
        .prefix(".runtime-")
        .tempdir_in(parent)?;
    let binary = stage.path().join("runtime");
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o700);
    }
    let mut file = opts.open(&binary)?;
    file.write_all(&data)?;
    file.sync_all()?;
    drop(file);
    if !validate(&binary) || !pin.verify(&fs::read(&binary)?) {
        return Err(io::Error::other("startup validation failed"));
    }
    fs::write(
        stage.path().join("receipt"),
        format!("sha256:{:x}", Sha256::digest(&data)),
    )?;
    if start.elapsed() >= Duration::from_secs(2700) {
        return Err(io::Error::other("install deadline"));
    }
    fs::rename(stage.path(), destination)?;
    let _ = stage.keep();
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atomic() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("release");
        let pin = Pin::Sha256(Sha256::digest(b"ok").into());
        assert!(
            publish(
                &target,
                2,
                u64::MAX,
                &pin,
                |_| Ok(b"no".to_vec()),
                |_| panic!()
            )
            .is_err()
        );
        assert!(
            publish(
                &target,
                2,
                u64::MAX,
                &pin,
                |_| Ok(b"ok".to_vec()),
                |_| false
            )
            .is_err()
        );
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
        publish(&target, 2, u64::MAX, &pin, |_| Ok(b"ok".to_vec()), |_| true).unwrap();
        assert!(target.join("receipt").is_file());
        assert_eq!(required(u64::MAX, true, &[]), None)
    }
}
