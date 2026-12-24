#![deny(unsafe_code)]
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
const DIR: &str = ".vibe/tmp/prompts";
fn ensure(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        other => other?,
    }
    if !path.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("expected real directory"));
    }
    Ok(())
}
/// Resolve the common Git directory, including linked worktrees.
fn exclude(root: &Path) -> io::Result<()> {
    let git = root.join(".git");
    let meta = git.symlink_metadata()?;
    let git = if meta.is_file() {
        let pointer = fs::read_to_string(&git)?;
        git.parent().unwrap().join(
            pointer
                .trim_end()
                .strip_prefix("gitdir: ")
                .ok_or_else(|| io::Error::other("invalid Git pointer"))?,
        )
    } else {
        git
    };
    if !git.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("invalid Git directory"));
    }
    let common = match fs::read_to_string(git.join("commondir")) {
        Ok(s) => git.join(s.trim_end()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => git,
        Err(e) => return Err(e),
    };
    let info = common.join("info");
    ensure(&info)?;
    let file = info.join("exclude");
    if let Ok(meta) = file.symlink_metadata()
        && !meta.is_file()
    {
        return Err(io::Error::other("invalid exclude file"));
    }
    let mut out = OpenOptions::new().append(true).create(true).open(&file)?;
    if !fs::read(&file)?
        .split(|b| *b == 10)
        .any(|s| s == b"/.vibe/tmp/")
    {
        out.write_all(b"\n/.vibe/tmp/\n")?
    }
    Ok(())
}
fn directory(root: &Path) -> io::Result<PathBuf> {
    let mut dir = root.to_owned();
    for part in DIR.split('/') {
        dir.push(part);
        ensure(&dir)?
    }
    Ok(dir)
}
pub struct Staged {
    path: PathBuf,
    pub link: String,
}
impl Staged {
    pub fn turn_end(&self) -> io::Result<()> {
        match fs::remove_file(&self.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}
pub fn stage(root: &Path, now: u64, text: &str) -> io::Result<Staged> {
    exclude(root)?;
    let dir = directory(root)?;
    let mut tmp = tempfile::Builder::new()
        .prefix(&format!("paste-{now}-"))
        .suffix(".txt")
        .tempfile_in(dir)?;
    tmp.write_all(text.as_bytes())?;
    tmp.as_file().sync_all()?;
    let (_, path) = tmp.keep()?;
    let link = format!("@{DIR}/{}", path.file_name().unwrap().to_string_lossy());
    Ok(Staged { path, link })
}
pub fn sweep(root: &Path, now: SystemTime) -> io::Result<usize> {
    let mut count = 0;
    for entry in fs::read_dir(directory(root)?)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if entry.file_type()?.is_file()
            && name
                .strip_prefix("paste-")
                .and_then(|n| n.strip_suffix(".txt"))
                .and_then(|n| n.split_once('-'))
                .is_some_and(|(t, id)| {
                    t.parse::<u64>().is_ok()
                        && !id.is_empty()
                        && id.bytes().all(|b| b.is_ascii_alphanumeric())
                })
            && now
                .duration_since(entry.metadata()?.modified()?)
                .unwrap_or_default()
                > Duration::from_secs(7 * 86400)
        {
            fs::remove_file(entry.path())?;
            count += 1
        }
    }
    Ok(count)
}
