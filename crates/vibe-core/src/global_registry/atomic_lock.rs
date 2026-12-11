specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REGISTRY-PROVIDED-BY-PROVENANCE");

use super::{GlobalRegistryConfig, GlobalRegistryError};
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

/// Serialize read-modify-write updates to one physical registry layer.
/// The persistent sidecar (never the replaced inode) is the locking identity.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-097#REGISTRY-PROVIDED-BY-PROVENANCE"
)]
pub fn mutate_registry_file_locked<T, F>(reg_path: &Path, f: F) -> Result<T, GlobalRegistryError>
where
    F: FnOnce(&mut GlobalRegistryConfig) -> Result<T, GlobalRegistryError>,
{
    let io_err = |source| GlobalRegistryError::Io {
        path: reg_path.into(),
        source,
    };
    let name = reg_path
        .file_name()
        .ok_or_else(|| io_err(io::Error::other("registry path needs a filename")))?;
    let parent = reg_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Dir::create_ambient_dir_all(parent, cap_std::ambient_authority()).map_err(io_err)?;
    let dir = Dir::open_ambient_dir(parent, cap_std::ambient_authority()).map_err(io_err)?;
    let mut lock_name = name.to_owned();
    lock_name.push(".lock");
    let lock = dir
        .open_with(
            lock_name,
            OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .follow(FollowSymlinks::No),
        )
        .map_err(io_err)?
        .into_std();
    lock.lock().map_err(io_err)?;
    let existing = match dir.open_with(
        name,
        OpenOptions::new().read(true).follow(FollowSymlinks::No),
    ) {
        Ok(mut file) => {
            let mut buf = String::new();
            file.read_to_string(&mut buf).map_err(io_err)?;
            Some(buf)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(io_err(e)),
    };
    let parse_err = |source| GlobalRegistryError::Parse {
        path: reg_path.into(),
        source,
    };
    let mut cfg = existing
        .as_deref()
        .map(toml::from_str)
        .transpose()
        .map_err(parse_err)?
        .unwrap_or_default();
    let result = f(&mut cfg)?;
    let text =
        crate::toml_preserve::render_preserving(existing.as_deref(), &cfg).map_err(|source| {
            GlobalRegistryError::Serialize {
                path: reg_path.into(),
                source,
            }
        })?;
    // Reject malformed typed mutations before replacing previously valid bytes.
    toml::from_str::<GlobalRegistryConfig>(&text).map_err(parse_err)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(io_err)?;
    tmp.write_all(text.as_bytes()).map_err(io_err)?;
    tmp.as_file().sync_all().map_err(io_err)?;
    tmp.persist(reg_path).map_err(|e| io_err(e.error))?;
    Ok(result)
}
