//! Tie the parser's actual reads to a local commit; Git status alone is not a read witness.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE");

use specmap_core::observed::{Kind, ReadWitness};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use vibe_requirements::coverage::provider::MapState;
use vibe_workspace::vibedeps::sha256_bytes;

fn command(root: &Path) -> Command {
    let mut git = Command::new("git");
    git.current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
        ]);
    git
}
fn git(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = command(root).args(args).output().ok()?;
    out.status.success().then_some(out.stdout)
}
fn full_oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) struct Boundary {
    head: Option<String>,
    status: MapState,
}
impl Boundary {
    pub(super) fn capture(root: &Path) -> Self {
        let head = git(root, &["rev-parse", "--verify", "HEAD^{commit}"])
            .and_then(|b| String::from_utf8(b).ok())
            .map(|s| s.trim_end().to_owned())
            .filter(|s| full_oid(s));
        let status = (|| {
            let top = String::from_utf8(git(root, &["rev-parse", "--show-toplevel"])?).ok()?;
            if fs::canonicalize(top.strip_suffix('\n')?).ok()? != root.canonicalize().ok()? {
                return None;
            }
            // Lowercase tags (assume-unchanged), S (skip-worktree), unresolved stages
            // and unrecognized tags cannot establish the index/worktree relationship.
            let flags = git(root, &["ls-files", "-v", "-z"])?;
            if flags
                .split(|&b| b == 0)
                .any(|e| !e.is_empty() && !e.starts_with(b"H "))
            {
                return None;
            }
            let status = git(
                root,
                &[
                    "status",
                    "--porcelain=v1",
                    "-z",
                    "--untracked-files=all",
                    "--ignore-submodules=none",
                ],
            )?;
            Some(if status.is_empty() {
                MapState::Clean
            } else {
                MapState::Dirty
            })
        })()
        .unwrap_or(MapState::Unknown);
        Self { head, status }
    }

    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE"
    )]
    pub(super) fn finish(self, root: &Path, witness: &ReadWitness) -> (Option<String>, MapState) {
        let state = match (&self.head, self.status) {
            (_, _) if witness.incomplete => MapState::Unknown,
            (Some(oid), MapState::Clean) => verify(root, oid, witness).unwrap_or(MapState::Unknown),
            (_, state) => state,
        };
        let after = Self::capture(root);
        if self.head.is_none() || self.head != after.head {
            return (None, MapState::Unknown);
        }
        let state = match (state, after.status) {
            (MapState::Unknown, _) | (_, MapState::Unknown) => MapState::Unknown,
            (MapState::Clean, MapState::Clean) => MapState::Clean,
            _ => MapState::Dirty,
        };
        (self.head, state)
    }
}

struct Entry {
    kind: Kind,
    mode: u32,
    oid: String,
}
fn tree(root: &Path, head: &str) -> Option<HashMap<PathBuf, Entry>> {
    let listing = git(root, &["ls-tree", "-r", "-t", "-z", "--full-tree", head])?;
    let mut entries = HashMap::new();
    for row in listing.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        let (fields, name) = std::str::from_utf8(row).ok()?.split_once('\t')?;
        let mut f = fields.split(' ');
        let mode = u32::from_str_radix(f.next()?, 8).ok()?;
        let kind = match (mode, f.next()?) {
            (0o040000, "tree") => Kind::Directory,
            (0o100644 | 0o100755, "blob") => Kind::File,
            (0o120000, "blob") => Kind::Link,
            (0o160000, "commit") => Kind::Other,
            _ => return None,
        };
        let oid = f.next()?;
        if !full_oid(oid) || oid.len() != head.len() || f.next().is_some() {
            return None;
        }
        entries.insert(
            name.into(),
            Entry {
                kind,
                mode,
                oid: oid.into(),
            },
        );
    }
    Some(entries)
}
fn kind(root: &Path, path: &Path) -> Option<Kind> {
    match fs::symlink_metadata(root.join(path)) {
        Ok(m) => Some(m.file_type().into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Kind::Absent),
        Err(_) => None,
    }
}

fn verify(root: &Path, head: &str, w: &ReadWitness) -> Option<MapState> {
    let entries = tree(root, head)?;
    let dirs: HashSet<_> = w.directories.iter().map(PathBuf::as_path).collect();
    // The witness does not delimit multiple walks of one directory. A union
    // of two partial enumerations is not proof that either saw the full tree.
    if dirs.len() != w.directories.len() {
        return None;
    }
    let mut children = HashMap::<&Path, HashSet<&Path>>::new();
    let mut walk_root_dups = HashSet::new();
    for (p, seen) in &w.membership {
        if !p
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return None;
        }
        if p.ancestors()
            .skip(1)
            .filter(|a| !a.as_os_str().is_empty())
            .any(|a| !matches!(kind(root, a), Some(Kind::Absent | Kind::Directory)))
        {
            return None;
        }
        let committed = entries.get(p).map_or(Kind::Absent, |e| e.kind);
        if matches!(seen, Kind::Link | Kind::Other) {
            return None;
        }
        if *seen != committed || *seen != kind(root, p)? {
            return Some(MapState::Dirty);
        }
        if *seen != Kind::Absent
            && let Some(parent) = p.parent()
            && dirs.contains(parent)
            && !children.entry(parent).or_default().insert(p)
        {
            // Wildcard expansion lists the child directory, then the walk records
            // it again as its root. Only enumerated directories get this repeat.
            if *seen != Kind::Directory || !dirs.contains(p.as_path()) || !walk_root_dups.insert(p)
            {
                return None;
            }
        }
    }
    // Include children missing from the walk, as well as late additions which Git
    // status cannot see (ignored files and even wholly empty directories).
    for p in entries.keys() {
        if let Some(dir) = p.parent()
            && dirs.contains(dir)
            && !children.get(dir).is_some_and(|c| c.contains(p.as_path()))
        {
            return Some(MapState::Dirty);
        }
    }
    for dir in dirs {
        if entries.get(dir).map(|e| e.kind) != Some(Kind::Directory)
            || kind(root, dir)? != Kind::Directory
        {
            return Some(MapState::Dirty);
        }
        let mut names = children.remove(dir).unwrap_or_default();
        for entry in fs::read_dir(root.join(dir)).ok()? {
            if !names.remove(dir.join(entry.ok()?.file_name()).as_path()) {
                return Some(MapState::Dirty);
            }
        }
        if !names.is_empty() {
            return Some(MapState::Dirty);
        }
    }
    verify_blobs(root, w, &entries)
}

fn verify_blobs(
    root: &Path,
    w: &ReadWitness,
    entries: &HashMap<PathBuf, Entry>,
) -> Option<MapState> {
    let project = vibe_safefs::Project::open(root).ok()?;
    let mut batch = command(root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let result = (|| {
        let mut input = batch.stdin.take()?;
        let mut output = BufReader::new(batch.stdout.take()?);
        let mut seen = HashMap::new();
        for b in &w.blobs {
            let Some(entry) = entries.get(&b.path) else {
                return Some(MapState::Dirty);
            };
            if entry.kind != Kind::File || b.mode? != entry.mode {
                return Some(MapState::Dirty);
            }
            if let Some(hash) = seen.insert(&b.path, &b.sha256) {
                if hash != &b.sha256 {
                    return Some(MapState::Dirty);
                }
                continue;
            }
            let source = project.read_source_observation(b.path.to_str()?).ok()??;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if source.permissions().mode() & 0o100 != entry.mode & 0o100 {
                    return Some(MapState::Dirty);
                }
            }
            if sha256_bytes(source.bytes()) != b.sha256 {
                return Some(MapState::Dirty);
            }
            // Compare raw blob bytes, not a payload SHA-256 to a framed Git OID.
            writeln!(input, "{}", entry.oid).ok()?;
            let mut header = String::new();
            output.read_line(&mut header).ok()?;
            let prefix = format!("{} blob ", entry.oid);
            let len: usize = header
                .strip_prefix(&prefix)?
                .strip_suffix('\n')?
                .parse()
                .ok()?;
            if len != source.bytes().len() {
                return Some(MapState::Dirty);
            }
            for chunk in source.bytes().chunks(8192) {
                let mut buf = [0; 8192];
                output.read_exact(&mut buf[..chunk.len()]).ok()?;
                if &buf[..chunk.len()] != chunk {
                    return Some(MapState::Dirty);
                }
            }
            let mut newline = [0];
            output.read_exact(&mut newline).ok()?;
            if newline[0] != b'\n' {
                return None;
            }
        }
        Some(MapState::Clean)
    })();
    let status = batch.wait().ok()?;
    if result == Some(MapState::Clean) && !status.success() {
        return None;
    }
    result
}
