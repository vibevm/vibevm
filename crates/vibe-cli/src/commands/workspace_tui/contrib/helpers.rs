use super::PackageInfo;
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_DIRECTORIES: usize = 4096;
const MAX_DEPTH: usize = 12;
const MAX_RESULTS: usize = 256;

/// Accept pasted shell-quoted paths as data; never interpret commands or escapes.
pub(super) fn pasted_path(text: &str) -> Result<PathBuf, String> {
    let text = text.trim();
    let text = if text.len() >= 2
        && ((text.starts_with('"') && text.ends_with('"'))
            || (text.starts_with('\'') && text.ends_with('\'')))
    {
        &text[1..text.len().saturating_sub(1)]
    } else {
        text
    };
    if text.is_empty() || text.len() > 4096 || text.chars().any(char::is_control) {
        return Err("Enter a local directory path".into());
    }
    let path = PathBuf::from(text);
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Parent traversal is not supported".into());
    }
    fs::canonicalize(path).map_err(|_| "Directory does not exist".into())
}

pub(super) fn package_info(path: &Path) -> Result<PackageInfo, String> {
    let manifest = path.join("vibe.toml");
    let meta = fs::symlink_metadata(&manifest).map_err(|_| "No vibe.toml in this directory")?;
    if !meta.is_file() || vibe_reflink::is_symlink_or_junction(&meta) || meta.len() > 1024 * 1024 {
        return Err("Manifest must be a regular file under 1 MiB".into());
    }
    let text = fs::read_to_string(manifest).map_err(|_| "Cannot read vibe.toml")?;
    let parsed =
        vibe_core::manifest::Manifest::parse_str(&text).map_err(|_| "Invalid vibe.toml")?;
    let package = parsed
        .package
        .ok_or("This is a project, not a publishable package")?;
    Ok(PackageInfo {
        coordinate: format!("{}/{}", package.group, package.name),
        version: package.version.to_string(),
        path: path.to_owned(),
    })
}

pub(super) struct ScanResult {
    pub packages: Vec<PackageInfo>,
    pub truncated: bool,
}
/// Do not follow directory links, traverse dependencies, or escape the chosen root.
pub(super) fn scan(root: &Path) -> Result<ScanResult, String> {
    if !root.is_dir() {
        return Err("Choose a directory".into());
    }
    let mut pending = vec![(root.to_owned(), 0)];
    let mut visited = 0;
    let mut packages = Vec::new();
    let mut truncated = false;
    while let Some((dir, depth)) = pending.pop() {
        if visited >= MAX_DIRECTORIES || packages.len() >= MAX_RESULTS {
            truncated = true;
            break;
        }
        visited += 1;
        if let Ok(info) = package_info(&dir) {
            packages.push(info);
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut children = Vec::new();
        for entry in entries.take(MAX_DIRECTORIES + 1).flatten() {
            let Ok(kind) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if vibe_reflink::is_symlink_or_junction(&kind) || !kind.is_dir() {
                continue;
            }
            let name = entry.file_name();
            if matches!(
                name.to_str(),
                Some(".git" | ".vibe" | "vibedeps" | "target" | "node_modules")
            ) {
                continue;
            }
            if depth >= MAX_DEPTH {
                truncated = true;
                continue;
            }
            children.push((entry.path(), depth + 1));
            if pending.len() + children.len() >= MAX_DIRECTORIES {
                truncated = true;
                break;
            }
        }
        children.sort_by(|a, b| b.0.cmp(&a.0));
        pending.extend(children);
    }
    packages.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ScanResult {
        packages,
        truncated,
    })
}

pub(super) fn safe(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(512).collect()
}
