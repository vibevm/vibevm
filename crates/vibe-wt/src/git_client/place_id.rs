#![deny(unsafe_code)]
//! Physical checkout identity independent of branch and display path.
use super::invalid;
use crate::WtResult;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn canonical(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_owned())
}
fn identity(p: &Path) -> String {
    if let Some(s) = p.to_str() {
        if !s.starts_with('%') {
            return s.into();
        }
    }
    let mut id = String::from("%");
    for b in p.as_os_str().as_encoded_bytes() {
        use std::fmt::Write;
        write!(id, "{b:02x}").unwrap();
    }
    id
}
pub fn resolve_place_id(
    repo_root: &Path,
    common_dir: &Path,
    family_place_id: Option<&str>,
) -> String {
    if let Some(id) = family_place_id.filter(|s| !s.trim().is_empty()) {
        return id.into();
    }
    let dot = repo_root.join(".git");
    let common = canonical(common_dir);
    let admin = fs::read_to_string(&dot)
        .ok()
        .and_then(|s| {
            s.strip_prefix("gitdir: ")
                .map(|raw| canonical(&repo_root.join(raw.trim_end_matches(['\r', '\n']))))
        })
        .unwrap_or_else(|| canonical(&dot));
    if admin == common || canonical(repo_root) == common {
        return "wt0".into();
    }
    if admin.parent() == Some(common.join("worktrees").as_path())
        && let Some(name) = admin.file_name()
    {
        return format!("linked:{}", identity(Path::new(name)));
    }
    format!("checkout:{}", identity(&canonical(repo_root)))
}
/// Never claim the primary's legacy key for a linked checkout named wt0.
pub fn legacy_place_key<'a>(
    keys: impl IntoIterator<Item = &'a String>,
    id: &str,
    root: &Path,
) -> WtResult<Option<String>> {
    let admin = id.strip_prefix("linked:").filter(|s| *s != "wt0");
    let mut matches = keys.into_iter().filter(|k| {
        k.as_str() == id
            || Some(k.as_str()) == admin
            || (Path::new(k).is_absolute() && canonical(Path::new(k)) == canonical(root))
    });
    let first = matches.next().cloned();
    if matches.next().is_some() {
        return Err(invalid(
            "ambiguous legacy checkout keys; resolve before migration",
        ));
    }
    Ok(first)
}
