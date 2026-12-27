#![deny(unsafe_code)]
use super::invalid;
use crate::error::{WtError, WtResult};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
pub fn guard(path: &Path) -> WtResult<()> {
    for p in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        match fs::symlink_metadata(p) {
            Ok(m) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if m.file_attributes() & 0x400 != 0 {
                        return Err(invalid("reparse point"));
                    }
                }
                if m.is_symlink() || (p != path && !m.is_dir()) {
                    return Err(invalid(format!("unsafe path {}", p.display())));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(WtError::io(p, e)),
        }
    }
    Ok(())
}
pub fn read(path: &Path, max: usize) -> WtResult<Option<String>> {
    guard(path)?;
    let io = |e| WtError::io(path, e);
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(e)),
    };
    if !meta.is_file() || meta.len() > max as u64 {
        return Err(invalid(format!(
            "expected bounded regular file: {}",
            path.display()
        )));
    }
    let f = File::open(path).map_err(io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = f.metadata().map_err(io)?;
        if (m.dev(), m.ino()) != (meta.dev(), meta.ino()) {
            return Err(invalid("file changed"));
        }
    }
    let mut s = String::new();
    f.take(max as u64 + 1).read_to_string(&mut s).map_err(io)?;
    if s.len() > max {
        return Err(invalid("size limit"));
    }
    Ok(Some(s))
}
pub fn prepare(path: &Path, private: bool) -> WtResult<()> {
    guard(path)?;
    let dir = path.parent().ok_or_else(|| invalid("missing parent"))?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir).map_err(|e| WtError::io(dir, e))?;
    guard(path)?;
    #[cfg(unix)]
    if private && dir.file_name().is_some() {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| WtError::io(dir, e))?;
    }
    Ok(())
}
pub fn lock(path: &Path) -> WtResult<File> {
    let p = path.with_extension("lock");
    prepare(&p, true)?;
    let mut opts = File::options();
    opts.create(true).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let f = opts.open(&p).map_err(|e| WtError::io(&p, e))?;
    f.lock().map_err(|e| WtError::io(&p, e))?;
    Ok(f)
}
pub fn atomic(
    path: &Path,
    data: &str,
    private: bool,
    expected: Option<&str>,
    max: usize,
) -> WtResult<()> {
    if data.len() > max {
        return Err(invalid("size limit"));
    }
    prepare(path, private)?;
    let dir = path.parent().unwrap();
    let io = |e| WtError::io(path, e);
    let mut f = tempfile::NamedTempFile::new_in(dir).map_err(io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(io)?;
    }
    f.write_all(data.as_bytes()).map_err(io)?;
    f.as_file().sync_all().map_err(io)?;
    if read(path, max)?.as_deref() != expected {
        return Err(invalid("stale write plan"));
    }
    if expected.is_none() {
        f.persist_noclobber(path)
    } else {
        f.persist(path)
    }
    .map_err(|e| io(e.error))?;
    #[cfg(unix)]
    File::open(dir).and_then(|d| d.sync_all()).map_err(io)?;
    Ok(())
}
