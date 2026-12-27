#![deny(unsafe_code)]
use anyhow::{Result, ensure};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Cursor, Read, Write},
    path::Path,
};
use vibe_agent_projection::skills::validate_paths;
const ENTRY: u64 = 64 * 1024 * 1024;
const TOTAL: u64 = 512 * 1024 * 1024;
const COUNT: usize = 8192;
#[derive(Debug, thiserror::Error)]
pub enum Limit {
    #[error("tar-number-limit")]
    Number,
    #[error("tar-path-limit")]
    Path,
}
pub fn pack(path: &Path, mut files: Vec<(String, u32, Option<&[u8]>)>) -> Result<()> {
    files.sort_by(|a, b| a.0.cmp(&b.0));
    ensure!(files.len() <= COUNT);
    validate_paths(
        &files
            .iter()
            .filter(|x| x.2.is_some())
            .map(|x| x.0.clone())
            .collect::<Vec<_>>(),
    )?;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    let mut builder = tar::Builder::new(GzEncoder::new(tmp.as_file_mut(), Compression::default()));
    for (i, (name, mode, data)) in files.into_iter().enumerate() {
        validate_paths(std::slice::from_ref(&name))?;
        let bytes = data.unwrap_or_default();
        if bytes.len() > 0o77777777777u64 as usize {
            return Err(Limit::Number.into());
        }
        if name.len() > 4096 {
            return Err(Limit::Path.into());
        }
        let mut h = tar::Header::new_ustar();
        h.set_mode(mode & 0o7777);
        h.set_uid(0);
        h.set_gid(0);
        h.set_mtime(0);
        h.set_size(bytes.len() as u64);
        h.set_entry_type(if data.is_some() {
            tar::EntryType::Regular
        } else {
            tar::EntryType::Directory
        });
        if h.set_path(&name).is_err() {
            builder.append_pax_extensions([("path", name.as_bytes())])?;
            h = {
                let mut clean = tar::Header::new_ustar();
                clean.set_mode(mode & 0o7777);
                clean.set_uid(0);
                clean.set_gid(0);
                clean.set_mtime(0);
                clean.set_size(bytes.len() as u64);
                clean.set_entry_type(h.entry_type());
                clean.set_path(format!("entry-{i}"))?;
                clean
            };
        }
        h.set_cksum();
        builder.append(&h, bytes)?;
    }
    builder.into_inner()?.finish()?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}
struct Stage<'a> {
    root: &'a Path,
    total: u64,
    count: usize,
    paths: Vec<String>,
}
impl Stage<'_> {
    fn entry(&mut self, raw: &str, dir: bool, size: u64, input: impl Read) -> Result<()> {
        self.count += 1;
        ensure!(self.count <= COUNT && size <= ENTRY && self.total + size <= TOTAL);
        self.total += size;
        let name = if dir {
            raw.strip_suffix('/').unwrap_or(raw)
        } else {
            raw
        };
        ensure!(name.len() <= 4096);
        validate_paths(&[name.into()])?;
        let dst = self.root.join(name);
        if dir {
            ensure!(size == 0);
            fs::create_dir_all(dst)?;
        } else {
            self.paths.push(name.into());
            fs::create_dir_all(dst.parent().unwrap())?;
            let mut out = File::create_new(dst)?;
            ensure!(io::copy(&mut input.take(size + 1), &mut out)? == size);
            out.flush()?;
        }
        Ok(())
    }
}
/// The caller supplies an existing, empty destination; no unverified content is published.
pub fn extract(bytes: &[u8], expected: &str, dest: &Path) -> Result<()> {
    ensure!(
        bytes.len() <= 41943040
            && format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(expected),
        "checksum mismatch"
    );
    ensure!(dest.symlink_metadata()?.is_dir() && fs::read_dir(dest)?.next().is_none());
    let dest = dest.canonicalize()?;
    let tmp = tempfile::tempdir_in(&dest)?;
    let mut stage = Stage {
        root: tmp.path(),
        total: 0,
        count: 0,
        paths: vec![],
    };
    if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
        ensure!(zip.len() <= COUNT);
        for i in 0..zip.len() {
            let mut f = zip.by_index(i)?;
            let name = std::str::from_utf8(f.name_raw())?.to_string();
            let ty = f.unix_mode().unwrap_or(0) & 0o170000;
            ensure!(ty == 0 || ty == if f.is_dir() { 0o040000 } else { 0o100000 });
            stage.entry(&name, f.is_dir(), f.size(), &mut f)?;
        }
    } else {
        let decoder = GzDecoder::new(bytes);
        let mut tar = tar::Archive::new(decoder.take(TOTAL + 16 * 1024 * 1024));
        for e in tar.entries()? {
            let mut f = e?;
            let ty = f.header().entry_type();
            ensure!(ty.is_file() || ty.is_dir());
            let path = std::str::from_utf8(&f.path_bytes())?.to_owned();
            stage.entry(&path, ty.is_dir(), f.size(), &mut f)?;
        }
        let mut decoder = tar.into_inner();
        io::copy(&mut decoder, &mut io::sink())?;
        ensure!(decoder.limit() > 0);
    }
    validate_paths(&stage.paths)?;
    let mut moved = vec![];
    let publish = (|| -> Result<()> {
        for f in fs::read_dir(tmp.path())? {
            let f = f?;
            let target = dest.join(f.file_name());
            ensure!(!target.try_exists()?);
            fs::rename(f.path(), &target)?;
            moved.push((target, f.path()));
        }
        Ok(())
    })();
    if let Err(e) = publish {
        for (dst, src) in moved.into_iter().rev() {
            fs::rename(dst, src)?
        }
        return Err(e);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reproducible_pax_and_checksum() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("a");
        let b = root.path().join("b");
        let name = "x".repeat(125);
        for path in [&a, &b] {
            pack(path, vec![(name.clone(), 0o644, Some(b"hello"))]).unwrap();
        }
        assert!(pack(&a, vec![]).is_err());
        let data = fs::read(a).unwrap();
        assert_eq!(data, fs::read(b).unwrap());
        let out = tempfile::tempdir().unwrap();
        assert!(extract(&data, "bad", out.path()).is_err());
        extract(&data, &format!("{:x}", Sha256::digest(&data)), out.path()).unwrap();
        assert_eq!(fs::read(out.path().join(name)).unwrap(), b"hello");
    }
}
