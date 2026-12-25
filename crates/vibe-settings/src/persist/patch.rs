#![deny(unsafe_code)]
//! Targeted layer edits; revisions compare exact source bytes, including BOM.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Component, Path},
    sync::atomic::{AtomicU64, Ordering},
};
use toml_edit::{DocumentMut, Item, Table};
#[derive(Clone, PartialEq, Eq)]
pub struct Revision(pub(crate) Option<String>);
fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "unsafe or read-only layer")
}
pub fn check(path: &Path) -> io::Result<()> {
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(denied());
    }
    for p in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        match p.symlink_metadata() {
            Ok(m) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if m.file_attributes() & 1024 != 0 {
                        return Err(denied());
                    }
                }
                if m.is_symlink() || if p == path { !m.is_file() } else { !m.is_dir() } {
                    return Err(denied());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
fn options() -> OpenOptions {
    let mut o = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(0o400000);
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(0x100);
    }
    o
}
pub fn read(path: &Path) -> io::Result<Revision> {
    check(path)?;
    match options().read(true).open(path) {
        Ok(f) => Ok(Revision(Some(io::read_to_string(f)?))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Revision(None)),
        Err(e) => Err(e),
    }
}
fn invalid(e: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}
pub fn patch(
    path: &Path,
    base: &Revision,
    section: &str,
    changes: &toml::Table,
) -> io::Result<Revision> {
    let raw = base.0.as_deref().unwrap_or_default();
    toml::from_str::<toml::Table>(raw).map_err(invalid)?;
    let bom = raw.starts_with('\u{feff}');
    let mut doc = raw
        .trim_start_matches('\u{feff}')
        .parse::<DocumentMut>()
        .map_err(invalid)?;
    let table = doc
        .entry(section)
        .or_insert(Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| invalid("not a table"))?;
    for (k, v) in changes {
        if section == "agents" && !crate::portable::valid(k, v) {
            return Err(invalid("not portable"));
        }
        let mut new = toml::to_string(&toml::Table::from_iter([(k.clone(), v.clone())]))
            .map_err(invalid)?
            .parse::<DocumentMut>()
            .map_err(invalid)?
            .remove(k)
            .ok_or_else(|| invalid("missing value"))?;
        if let Some(old) = table.get_mut(k) {
            if let (Some(a), Some(b)) = (old.as_value(), new.as_value_mut()) {
                *b.decor_mut() = a.decor().clone();
            }
            *old = new;
        } else {
            table.insert(k, new);
        }
    }
    let mut out = doc.to_string();
    if bom {
        out.insert(0, '\u{feff}');
    }
    if !raw.is_empty() && !raw.ends_with('\n') && out.ends_with('\n') {
        out.pop();
    }
    if raw.contains("\r\n") {
        out = out.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    toml::from_str::<toml::Table>(&out).map_err(invalid)?;
    install(path, base, out)
}
pub(crate) fn install(path: &Path, base: &Revision, out: String) -> io::Result<Revision> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    check(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    check(path)?;
    let lock = path.with_added_extension("lock");
    check(&lock)?;
    let guard = options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(lock)?;
    guard.try_lock().map_err(io::Error::from)?;
    let verify = || -> io::Result<()> {
        if read(path)? != *base {
            return Err(io::Error::new(io::ErrorKind::WouldBlock, "stale revision"));
        }
        if base.0.is_some() {
            if path.metadata()?.permissions().readonly() {
                return Err(denied());
            }
            options().write(true).open(path)?;
        }
        Ok(())
    };
    verify()?;
    let tmp = path.with_added_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = options().write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        file.write_all(out.as_bytes())?;
        if base.0.is_some() {
            file.set_permissions(path.metadata()?.permissions())?;
        }
        file.sync_all()?;
        drop(file);
        verify()?;
        if base.0.is_some() {
            fs::rename(&tmp, path)?;
        } else {
            fs::hard_link(&tmp, path)?;
            fs::remove_file(&tmp)?;
        }
        #[cfg(unix)]
        File::open(parent)?.sync_all()?;
        Ok(Revision(Some(out)))
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
