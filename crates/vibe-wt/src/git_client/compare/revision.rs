#![deny(unsafe_code)]
use super::{DirDiffEntry, RevisionBlob, bounded, entry, invalid, regular, validate};
use crate::{WtError, WtResult, git::INHERITED_GIT_PATH_VARS};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
};

fn command(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    for key in INHERITED_GIT_PATH_VARS {
        cmd.env_remove(key);
    }
    cmd.current_dir(root)
        .args([
            "--no-optional-locks",
            "--literal-pathspecs",
            "--no-replace-objects",
        ])
        .stdin(Stdio::null());
    cmd
}
fn run(root: &Path, args: &[&str]) -> WtResult<Vec<u8>> {
    let out = command(root)
        .args(args)
        .output()
        .map_err(|e| WtError::io(root, e))?;
    if !out.status.success() {
        return Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status.code(),
        });
    }
    Ok(out.stdout)
}
fn text(bytes: &[u8]) -> WtResult<&str> {
    std::str::from_utf8(bytes).map_err(|_| invalid("non-UTF8 Git output"))
}
// Freeze a moving branch before checking the size and reading content.
fn tree(root: &Path, rev: &str) -> WtResult<String> {
    let oid = run(
        root,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{rev}^{{tree}}"),
        ],
    )?;
    Ok(text(&oid)?.trim().to_owned())
}
fn records(bytes: &[u8]) -> impl Iterator<Item = WtResult<&str>> {
    bytes.split(|b| *b == 0).filter(|b| !b.is_empty()).map(text)
}
fn blob(root: &Path, rev: &str, rel: &str) -> WtResult<Option<(String, u64)>> {
    validate(rel)?;
    let tree = tree(root, rev)?;
    let spec = format!("{tree}:{rel}");
    let size = run(root, &["cat-file", "-s", &spec]);
    let info = run(root, &["ls-tree", "-z", &tree, "--", rel])?;
    if info.is_empty() {
        return Ok(None);
    }
    if !info.starts_with(b"100") {
        return Err(invalid("revision path is not a regular file"));
    }
    let size = text(&size?)?
        .trim()
        .parse()
        .map_err(|_| invalid("invalid blob size"))?;
    Ok(Some((spec, size)))
}
fn stream(root: &Path, spec: &str, size: u64, out: &mut dyn Write) -> WtResult<u64> {
    let error = |e| WtError::io(root, e);
    let mut child = command(root)
        .args(["cat-file", "blob", spec])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(error)?;
    let result = if let Some(stdout) = child.stdout.take() {
        io::copy(&mut stdout.take(size.saturating_add(1)), out)
    } else {
        Err(io::Error::other("missing Git stdout"))
    };
    let status = child.wait().map_err(error)?;
    let count = result.map_err(error)?;
    if !status.success() || count != size {
        return Err(invalid("incomplete or oversized Git blob"));
    }
    Ok(count)
}
pub(super) fn copy_blob(
    root: &Path,
    rev: &str,
    rel: &str,
    size: u64,
    out: &mut dyn Write,
) -> WtResult<u64> {
    let (spec, current) = blob(root, rev, rel)?.ok_or_else(|| invalid("revision file missing"))?;
    if current != size {
        return Err(invalid("revision changed; refresh comparison"));
    }
    stream(root, &spec, size, out)
}
pub fn read_revision_blob_bounded(
    worktree_root: &Path,
    rev: &str,
    rel_path: &str,
    max_bytes: usize,
) -> WtResult<Option<RevisionBlob>> {
    let Some((spec, size)) = blob(worktree_root, rev, rel_path)? else {
        return Ok(None);
    };
    bounded(rel_path, size, max_bytes, || {
        let mut bytes = Vec::new();
        stream(worktree_root, &spec, size, &mut bytes)?;
        Ok(bytes)
    })
    .map(Some)
}
fn matches_blob(root: &Path, file: File, oid: &str) -> WtResult<bool> {
    // Hash the already-open descriptor, not a path Git might follow through a link.
    let out = command(root)
        .args(["hash-object", "--stdin", "--no-filters"])
        .stdin(file)
        .output()
        .map_err(|e| WtError::io(root, e))?;
    if !out.status.success() {
        return Err(invalid("Git could not hash working file"));
    }
    Ok(text(&out.stdout)?.trim() == oid)
}
/// Compare raw bytes, without applying checkout filters. Includes tracked paths
/// absent from the selected revision, even when untracked files are hidden.
pub fn compare_dir_with_revision(
    worktree_root: &Path,
    rev: &str,
    rel_dir_prefix: Option<&str>,
    include_untracked: bool,
) -> WtResult<Vec<DirDiffEntry>> {
    let root = worktree_root;
    let tree = tree(root, rev)?;
    let mut ls = vec!["ls-tree", "-r", "-l", "-z", &tree, "--"];
    let mut paths = vec!["ls-files", "--cached", "-z"];
    if include_untracked {
        paths.extend(["--others", "--exclude-standard"]);
    }
    paths.push("--");
    if let Some(prefix) = rel_dir_prefix.filter(|p| !p.is_empty() && *p != ".") {
        let prefix = prefix.trim_end_matches('/');
        validate(prefix)?;
        ls.push(prefix);
        paths.push(prefix);
    }
    let mut files = BTreeMap::new();
    let listing = run(root, &ls)?;
    for record in records(&listing) {
        let (header, path) = record?
            .split_once('\t')
            .ok_or_else(|| invalid("bad ls-tree record"))?;
        if !header.starts_with("100") {
            continue;
        }
        let mut fields = header.split_ascii_whitespace().skip(2);
        let oid = fields.next().ok_or_else(|| invalid("missing blob id"))?;
        let size = fields
            .next()
            .and_then(|n| n.parse::<u64>().ok())
            .ok_or_else(|| invalid("missing blob size"))?;
        files.insert(path.to_owned(), Some((oid, size)));
    }
    for path in records(&run(root, &paths)?) {
        files.entry(path?.to_owned()).or_insert(None);
    }
    let mut rows = Vec::new();
    for (path, left) in files {
        let file = regular(root, &path, true)?;
        if file.is_none() && left.is_none() {
            continue;
        }
        let meta = file
            .as_ref()
            .map(File::metadata)
            .transpose()
            .map_err(|e| WtError::io(root, e))?;
        let equal = match (left, file, &meta) {
            (Some((oid, size)), Some(f), Some(m)) if size == m.len() => matches_blob(root, f, oid)?,
            _ => false,
        };
        rows.push(entry(
            path,
            left.map(|(_, size)| size),
            meta.as_ref(),
            equal,
        ));
    }
    Ok(rows)
}
