#![deny(unsafe_code)]
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Component, Path, PathBuf},
};

/// The host supplies the state root. Never follow a link into a provider's own home.
fn managed(root: &Path, id: &str) -> io::Result<PathBuf> {
    if !root.is_absolute()
        || root
            .components()
            .any(|c| c == Component::ParentDir || c.as_os_str().eq_ignore_ascii_case(".codex"))
        || id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    for ancestor in root.ancestors() {
        if !ancestor.symlink_metadata()?.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    let mut path = root.to_owned();
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    for component in ["accounts", "codex", id] {
        path.push(component);
        match builder.create(&path) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => (),
        }
        let meta = path.symlink_metadata()?;
        if !meta.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            if meta.uid() != root.metadata()?.uid() || meta.permissions().mode() & 0o777 != 0o700 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
    }
    Ok(path)
}

pub(crate) fn apply(
    root: &Path,
    id: &str,
    env: &mut BTreeMap<String, String>,
) -> Result<(), &'static str> {
    if id != "system" {
        let path = managed(root, id).map_err(|_| "invalid_home")?;
        env.insert(
            "CODEX_HOME".into(),
            path.to_str().ok_or("invalid_home")?.into(),
        );
    }
    Ok(())
}

pub(crate) fn configured(
    settings: &serde_json::Value,
    env: &mut BTreeMap<String, String>,
) -> Result<(), &'static str> {
    let root = std::env::var_os("VIBE_AGENTS_STATE_DIR").map(PathBuf::from);
    let pool = root
        .as_deref()
        .map(crate::state_api::w5::Accounts::load)
        .transpose()
        .map_err(|_| "invalid_home")?;
    let selected = settings["accounts"]["active_codex"].as_str();
    let id = pool
        .as_ref()
        .filter(|a| a.pools.contains_key("codex"))
        .map(|a| a.active("codex"))
        .or(selected);
    if let Some(id) = id {
        let root = root
            .or_else(crate::sessions::history::host_dir)
            .ok_or("invalid_home")?;
        apply(&root, id, env)?;
    }
    Ok(())
}

#[test]
fn private_account_home() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let mut env = BTreeMap::new();
    apply(&root, "system", &mut env).unwrap();
    assert!(env.is_empty() && !root.join("accounts").exists());
    for id in ["..", "a/b", r"a\b", "/outside", ""] {
        assert!(managed(&root, id).is_err());
    }
    apply(&root, "one", &mut env).unwrap();
    let path = root.join("accounts/codex/one");
    assert_eq!(Path::new(&env["CODEX_HOME"]), path);
    assert_eq!(managed(&root, "one").unwrap(), path);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        symlink(&path, path.with_file_name("two")).unwrap();
        assert!(managed(&root, "two").is_err());
        let other = root.join("other");
        fs::create_dir(&other).unwrap();
        symlink(&path, other.join("accounts")).unwrap();
        assert!(managed(&other, "one").is_err());
        assert!(!path.join("codex").exists());
    }
}
