#![deny(unsafe_code)]
//! Capture a parent index without letting Git refresh or lock the real one.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{invalid, transfer_files};
use crate::{WtError, WtResult, git::run_git, hydrate::ProtectionManifest};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) fn git(root: &Path, index: Option<&Path>, args: &[&str]) -> WtResult<Vec<u8>> {
    let mut argv = vec!["--no-optional-locks", "-c", "core.fsmonitor=false"];
    argv.extend_from_slice(args);
    let env = index.map(|p| [("GIT_INDEX_FILE", p.as_os_str())]);
    checked(root, &argv, env.as_ref().map_or(&[], |e| &e[..]))
}
fn checked(root: &Path, args: &[&str], env: &[(&str, &std::ffi::OsStr)]) -> WtResult<Vec<u8>> {
    let out = run_git(root, args, env, None)?;
    if !out.success {
        return Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).trim().into(),
            code: out.status_code,
        });
    }
    Ok(out.stdout)
}
fn text(raw: &[u8]) -> WtResult<&str> {
    std::str::from_utf8(raw)
        .map_err(|_| invalid("non-UTF-8 Git path is not supported; use --no-stash"))
}
fn line(raw: &[u8]) -> WtResult<&str> {
    let s = text(raw)?;
    Ok(s.strip_suffix("\r\n")
        .or_else(|| s.strip_suffix('\n'))
        .unwrap_or(s))
}
pub(crate) fn head(root: &Path) -> WtResult<String> {
    Ok(line(&git(
        root,
        None,
        &["rev-parse", "--verify", "HEAD^{commit}"],
    )?)?
    .into())
}
fn records(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split(|b| *b == 0).filter(|s| !s.is_empty())
}
fn read_index(path: &Path) -> WtResult<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(path, e)),
    }
}
fn digest(bytes: Option<&[u8]>) -> Option<[u8; 32]> {
    bytes.map(|b| Sha256::digest(b).into())
}

pub(crate) fn base_manifest(parent: &Path, oid: &str) -> WtResult<ProtectionManifest> {
    let mut manifest = ProtectionManifest::from([PathBuf::from(".git"), PathBuf::from(".env.vwt")]);
    for raw in records(&git(parent, None, &["ls-tree", "-rz", "--name-only", oid])?) {
        manifest.insert(transfer_files::relative(text(raw)?)?);
    }
    Ok(manifest)
}
pub(crate) struct Snapshot {
    real: PathBuf,
    hash: Option<[u8; 32]>,
    tree: String,
    dirty_candidates: BTreeSet<PathBuf>,
    tracked: BTreeSet<PathBuf>,
    others: BTreeSet<PathBuf>,
    links: BTreeSet<PathBuf>,
}
impl Snapshot {
    pub(crate) fn capture(root: &Path, oid: &str) -> WtResult<Self> {
        Self::capture_in(root, oid, None)
    }
    fn capture_in(root: &Path, oid: &str, common: Option<&Path>) -> WtResult<Self> {
        let real = PathBuf::from(line(&git(
            root,
            None,
            &["rev-parse", "--path-format=absolute", "--git-path", "index"],
        )?)?);
        let bytes = read_index(&real)?;
        let hash = digest(bytes.as_deref());
        let temp = tempfile::tempdir().map_err(|e| WtError::io(&real, e))?;
        let index = temp.path().join("index");
        if let Some(b) = bytes {
            fs::write(&index, b).map_err(|e| WtError::io(&index, e))?;
        }
        let cmd = |args: &[&str]| git(root, Some(&index), args);
        if !line(&cmd(&["rev-parse", "--shared-index-path"])?)?.is_empty() {
            return Err(invalid("split index unsupported; use --no-stash"));
        }
        if !cmd(&["ls-files", "--unmerged", "-z"])?.is_empty() {
            return Err(invalid("resolve unmerged entries or use --no-stash"));
        }
        let flags = cmd(&["ls-files", "-v", "-z"])?;
        if records(&flags).any(|s| !s.starts_with(b"H ")) {
            return Err(invalid(
                "unsupported index flags (skip-worktree or assume-unchanged); use --no-stash",
            ));
        }
        // Both staged and unstaged gitlink changes must fail, including a removed gitlink.
        let mut dirty_candidates = BTreeSet::new();
        for args in [
            vec![
                "diff",
                "--cached",
                "--raw",
                "--no-renames",
                "--ignore-submodules=none",
                "-z",
                oid,
                "--",
            ],
            vec![
                "diff-files",
                "--raw",
                "--no-renames",
                "--ignore-submodules=none",
                "-z",
                "--",
            ],
        ] {
            let raw = cmd(&args)?;
            let mut fields = records(&raw);
            while let Some(rec) = fields.next() {
                let name = fields.next().ok_or_else(|| invalid("missing diff path"))?;
                dirty_candidates.insert(transfer_files::relative(text(name)?)?);
                if rec.starts_with(b":160000 ") || rec.get(8..15) == Some(b"160000 ") {
                    return Err(invalid("changed gitlink; use --no-stash"));
                }
            }
        }
        let mut tracked = BTreeSet::new();
        let mut links = BTreeSet::new();
        for record in records(&cmd(&["ls-files", "--stage", "-z"])?) {
            let (meta, name) = text(record)?
                .split_once('\t')
                .ok_or_else(|| invalid("malformed index entry"))?;
            let p = transfer_files::relative(name)?;
            if meta.starts_with("160000 ") {
                links.insert(p);
            } else {
                tracked.insert(p);
            }
        }
        let mut others = BTreeSet::new();
        for name in records(&cmd(&["ls-files", "--others", "--exclude-standard", "-z"])?) {
            others.insert(transfer_files::relative(text(name)?)?);
        }
        transfer_files::check_unlisted(root, &index, &links)?;
        let cmd = |args: &[&str]| match common {
            None => cmd(args),
            Some(dir) => isolated_git(root, dir, &index, args),
        };
        let tree = line(&cmd(&["write-tree"])?)?.to_owned();
        let count = records(&cmd(&["ls-tree", "-rz", "--name-only", &tree])?).count();
        if count != tracked.len() + links.len() {
            return Err(invalid(
                "intent-to-add index entries cannot be represented by a tree; use --no-stash",
            ));
        }
        Ok(Self {
            real,
            hash,
            tree,
            tracked,
            dirty_candidates,
            others,
            links,
        })
    }
    pub(crate) fn install(
        &self,
        parent: &Path,
        child: &Path,
        manifest: &mut ProtectionManifest,
    ) -> WtResult<BTreeSet<PathBuf>> {
        let mut copied_dirty = BTreeSet::new();
        git(child, None, &["read-tree", &self.tree])?;
        let cache = vibe_reflink::CapabilityCache::new();
        for path in self.tracked.union(&self.others) {
            transfer_files::copy(parent, child, path, self.tracked.contains(path), &cache)?;
            if self.tracked.contains(path)
                && self.dirty_candidates.contains(path)
                && fs::symlink_metadata(child.join(path))
                    .is_ok_and(|m| m.is_file() && !vibe_reflink::is_symlink_or_junction(&m))
            {
                copied_dirty.insert(path.clone());
            }
            manifest.insert(path.clone());
        }
        for path in &self.links {
            transfer_files::empty_gitlink(parent, child, path)?;
            manifest.insert(path.clone());
        }
        if line(&git(child, None, &["write-tree"])?)? != self.tree {
            return Err(invalid("child index differs from snapshot"));
        }
        if let Ok(repo) = crate::RepoContext::discover(parent) {
            let paths: Vec<_> = copied_dirty.union(&self.others).cloned().collect();
            if !paths.is_empty() {
                crate::local_history::hooks::copy_transferred_lineage(
                    &repo.git_common_dir,
                    &crate::WtEnv::from_process(),
                    parent,
                    child,
                    &paths,
                    None,
                );
            }
        }
        crate::git_client::reanchor::refresh_checkout(child)?;
        Ok(copied_dirty)
    }
    pub(crate) fn verify(&self) -> WtResult<()> {
        if digest(read_index(&self.real)?.as_deref()) != self.hash {
            return Err(invalid(
                "source_changed: parent index changed during transfer",
            ));
        }
        Ok(())
    }
}

pub(crate) fn isolated_git(
    root: &Path,
    common: &Path,
    index: &Path,
    args: &[&str],
) -> WtResult<Vec<u8>> {
    let objects = index.with_file_name("objects");
    fs::create_dir_all(&objects).map_err(|e| WtError::io(&objects, e))?;
    let alt = common.join("objects");
    let env = [
        ("GIT_OBJECT_DIRECTORY", objects.as_os_str()),
        ("GIT_ALTERNATE_OBJECT_DIRECTORIES", alt.as_os_str()),
        ("GIT_INDEX_FILE", index.as_os_str()),
    ];
    checked(root, args, if root == common { &env[..2] } else { &env })
}
pub(crate) fn capture_readonly_manifest(
    common: &Path,
    root: &Path,
    oid: &str,
) -> WtResult<ProtectionManifest> {
    let snap = Snapshot::capture_in(root, oid, Some(common))?;
    let mut m = base_manifest(root, oid)?;
    m.extend(snap.tracked);
    m.extend(snap.others);
    m.extend(snap.links);
    Ok(m)
}
