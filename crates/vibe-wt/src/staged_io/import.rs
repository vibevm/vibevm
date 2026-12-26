#![deny(unsafe_code)]
use super::*;
#[derive(Clone, Copy, Debug)]
pub enum Naming {
    Copy,
    Numbered,
}
pub(super) fn candidate(path: &Path, n: usize, naming: Naming) -> Result<PathBuf> {
    if n == 1 {
        return Ok(path.into());
    }
    let mut stem = path.file_stem().ok_or(Error::Path)?.to_owned();
    stem.push(match naming {
        Naming::Copy if n == 2 => " copy".into(),
        Naming::Copy => format!(" copy {}", n - 1),
        Naming::Numbered => format!(" ({n})"),
    });
    if let Some(ext) = path.extension() {
        stem.push(".");
        stem.push(ext)
    }
    Ok(path.with_file_name(stem))
}
#[derive(Debug)]
pub enum Import {
    Imported {
        path: PathBuf,
        directory: bool,
        renamed: bool,
    },
    SkippedSymlink,
    Failed(Error),
}
pub fn import(
    workspace: &Path,
    destination: &Path,
    sources: &[PathBuf],
    naming: Naming,
) -> Vec<Import> {
    sources
        .iter()
        .map(|s| one(workspace, destination, s, naming).unwrap_or_else(Import::Failed))
        .collect()
}
fn one(workspace: &Path, destination: &Path, source: &Path, naming: Naming) -> Result<Import> {
    let root = workspace.canonicalize()?;
    let dest = root.join(destination).canonicalize()?;
    if !dest.starts_with(&root)
        || !dest.is_dir()
        || source
            .components()
            .chain(destination.components())
            .any(|c| c == Component::ParentDir)
    {
        return Err(Error::Path);
    }
    if source.symlink_metadata()?.is_symlink() {
        return Ok(Import::SkippedSymlink);
    }
    let src = source.canonicalize()?;
    if src.starts_with(&root) || dest.starts_with(&src) {
        return Err(Error::Path);
    }
    let mut entries = Vec::new();
    let mut size = 0u64;
    for entry in walkdir::WalkDir::new(&src)
        .follow_root_links(false)
        .follow_links(false)
        .max_open(16)
    {
        let e = entry.map_err(io::Error::other)?;
        if e.path_is_symlink() {
            return Ok(Import::SkippedSymlink);
        }
        if entries.len() >= 10000 || e.depth() > 64 {
            return Err(Error::Limit);
        }
        if !e.file_type().is_dir() && !e.file_type().is_file() {
            return Err(Error::Path);
        }
        size = size.saturating_add(e.metadata().map_err(io::Error::other)?.len());
        if size > 1024 * 1024 * 1024 {
            return Err(Error::Limit);
        }
        entries.push((e.into_path(), size));
    }
    let directory = src.is_dir();
    let original = dest.join(src.file_name().ok_or(Error::Path)?);
    for n in 1..=10000 {
        let path = candidate(&original, n, naming)?;
        let create = if directory {
            fs::create_dir(&path).map(|_| None)
        } else {
            File::create_new(&path).map(Some)
        };
        let mut first = match create {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            r => r?,
        };
        let copied = (|| -> Result<()> {
            let mut previous = 0;
            for (from, total) in &entries {
                let expected = total - previous;
                previous = *total;
                if from.canonicalize()? != *from || from.symlink_metadata()?.is_symlink() {
                    return Err(Error::Moved);
                }
                let rel = from.strip_prefix(&src).map_err(|_| Error::Path)?;
                let to = if rel.as_os_str().is_empty() {
                    path.clone()
                } else {
                    path.join(rel)
                };
                if from.is_dir() {
                    if from != &src {
                        fs::create_dir(&to)?;
                    }
                    continue;
                }
                let mut input = regular(from)?.take(expected + 1);
                let mut output = match first.take() {
                    Some(f) => f,
                    None => File::create_new(to)?,
                };
                if io::copy(&mut input, &mut output)? != expected {
                    return Err(Error::Moved);
                }
            }
            Ok(())
        })();
        if let Err(e) = copied {
            drop(first);
            let _ = if directory {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
            return Err(e);
        }
        return Ok(Import::Imported {
            path,
            directory,
            renamed: n != 1,
        });
    }
    Err(Error::Conflict)
}
