#![deny(unsafe_code)]
use anyhow::Result;
use std::path::Path;
use vibe_safefs::{LockGuard, Pinned, Project};

pub(crate) fn directory(state: &Path, create: bool) -> Result<Pinned> {
    let root = Project::open(state)?.root_dir()?;
    #[cfg(windows)]
    if create {
        root.ensure_child("mcp")
    } else {
        root.open_child("mcp")
    }
    #[cfg(not(windows))]
    {
        root.verify_user_owned_parent()?;
        let (dir, _, _) = root
            .private_child_rehardening("mcp", create)?
            .ok_or_else(|| anyhow::anyhow!("private directory unavailable"))?;
        Ok(dir)
    }
}

/// Open the private sync directory beneath the pinned state root.
pub fn agent_directory(state: &Path, agent: &str) -> Result<Pinned> {
    let root = Project::open(state)?.root_dir()?;
    let name = format!("file-{agent}");
    #[cfg(windows)]
    return root.ensure_child(&name);
    #[cfg(not(windows))]
    {
        root.verify_user_owned_parent()?;
        root.private_child(&name, true)?
            .ok_or_else(|| anyhow::anyhow!("missing agent directory"))
    }
}

// Locks contain no secrets. The token and catalog themselves must be created
// with a protected current-user DACL and verified again on every Windows read.
pub fn lock(dir: &Pinned, name: &str) -> Result<LockGuard> {
    #[cfg(windows)]
    return dir.lock(name);
    #[cfg(not(windows))]
    dir.private_lock(name)
}

pub fn read(dir: &Pinned, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
    #[cfg(windows)]
    match vibe_safefs::windows_private_file::read(&dir.join(name), limit) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
    #[cfg(not(windows))]
    dir.read_private_metadata(name, limit)
}

pub fn write(project: &Project, dir: &Pinned, name: &str, bytes: &[u8]) -> Result<()> {
    #[cfg(windows)]
    {
        anyhow::ensure!(
            project.root_identity()? == dir.identity()?,
            "state directory changed"
        );
        vibe_safefs::windows_private_file::write_atomic(&dir.join(name), bytes)?;
    }
    #[cfg(not(windows))]
    project.write_atomic_in_with_mode(dir, name, bytes, Some(0o600))?;
    Ok(())
}
