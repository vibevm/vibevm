//! Stable path-keyed manifests; do not follow opaque entries or cross mounted volumes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read};
use vibe_reflink::{is_symlink_or_junction, volume_id};
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
struct Entry {
    mode: u32,
    kind: u8,
    size: u64,
    value: String,
}
fn utf8(p: &Path) -> WtResult<&str> {
    p.to_str()
        .ok_or_else(|| refused(p, "cannot losslessly journal non-UTF-8 paths"))
}
fn walk(
    root: &Path,
    path: &Path,
    vol: vibe_reflink::VolumeId,
    rows: &mut BTreeMap<String, Entry>,
    sync: bool,
) -> WtResult<()> {
    let m = fs::symlink_metadata(path).map_err(|e| WtError::io(path, e))?;
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::MetadataExt;
        m.mode()
    };
    #[cfg(not(unix))]
    let mode = u32::from(m.permissions().readonly());
    let key = utf8(
        path.strip_prefix(root)
            .map_err(|e| refused(path, e.to_string()))?,
    )?
    .to_owned();
    let (kind, size, value) = if is_symlink_or_junction(&m) {
        (
            2,
            0,
            utf8(&fs::read_link(path).map_err(|e| WtError::io(path, e))?)?.to_owned(),
        )
    } else {
        if volume_id(path).map_err(|e| refused(path, e.to_string()))? != vol {
            return Err(refused(path, "mounted subtree; unmount before relocating"));
        }
        if m.is_dir() {
            for ent in fs::read_dir(path).map_err(|e| WtError::io(path, e))? {
                walk(
                    root,
                    &ent.map_err(|e| WtError::io(path, e))?.path(),
                    vol,
                    rows,
                    sync,
                )?;
            }
            if sync {
                journal::sync_dir(path)?;
            }
            (0, 0, String::new())
        } else if m.is_file() {
            let mut f = fs::File::open(path).map_err(|e| WtError::io(path, e))?;
            let mut h = Sha256::new();
            let mut b = [0; 64 * 1024];
            loop {
                let n = f.read(&mut b).map_err(|e| WtError::io(path, e))?;
                if n == 0 {
                    break;
                }
                h.update(&b[..n]);
            }
            if sync {
                f.sync_all().map_err(|e| WtError::io(path, e))?;
            }
            (1, m.len(), format!("{:x}", h.finalize()))
        } else {
            return Err(refused(
                path,
                "unsupported special file; stop its owner and remove it first",
            ));
        }
    };
    rows.insert(
        key,
        Entry {
            mode,
            kind,
            size,
            value,
        },
    );
    Ok(())
}
pub(super) fn digest(root: &Path, sync: bool) -> WtResult<String> {
    let mut rows = BTreeMap::new();
    let vol = volume_id(root).map_err(|e| refused(root, e.to_string()))?;
    walk(root, root, vol, &mut rows, sync)?;
    let mut h = Sha256::new();
    for row in rows {
        let bytes = serde_json::to_vec(&row).map_err(|e| refused(root, e.to_string()))?;
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    }
    Ok(format!("{:x}", h.finalize()))
}
pub(super) fn matches(root: &Path, expected: &str, sync: bool) -> WtResult<()> {
    if digest(root, sync)? != expected {
        return Err(refused(
            root,
            "path, content, permissions or symlink mismatch; source retained",
        ));
    }
    Ok(())
}
