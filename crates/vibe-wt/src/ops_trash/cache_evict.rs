//! Freeze Git and filesystem evidence before staging, revalidate before disposal.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::{
    ledger::{dir_identity, file_identity_nofollow},
    *,
};
use crate::git::RepoContext;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Component,
};
/// Required tag prefix.
/// ```
/// assert_eq!(vibe_wt::ops_trash::CACHEDIR_TAG_SIGNATURE.len(),43);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub const CACHEDIR_TAG_SIGNATURE: &[u8; 43] = b"Signature: 8a477f597d28d172789f06886806bc55";
/// Known dependency directories; Git and secret checks still apply.
/// ```
/// assert!(vibe_wt::ops_trash::STRICT_DEP_CACHE_DIRS.contains(&".venv"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub const STRICT_DEP_CACHE_DIRS: &[&str] = &[
    "node_modules",
    ".venv",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".next/cache",
    ".turbo",
];
/// Scan budget per candidate.
/// ```
/// assert_eq!(vibe_wt::ops_trash::MAX_CACHE_SCAN_ENTRIES,50000);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub const MAX_CACHE_SCAN_ENTRIES: usize = 50_000;
fn relative(p: &Path) -> bool {
    !p.as_os_str().is_empty()
        && p.components().all(|c| matches!(c, Component::Normal(_)))
        && p.to_str().is_some_and(|s| {
            !s.split(std::path::is_separator)
                .any(|c| c == "." || c.is_empty())
                && !s.contains('\0')
        })
}
/// Reject unsafe components anywhere in a relative path.
/// ```
/// assert!(vibe_wt::ops_trash::is_protected_secret_or_config_path("x/.env".as_ref()));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn is_protected_secret_or_config_path(rel: &Path) -> bool {
    !relative(rel)
        || rel.iter().any(|c| {
            let s = c.to_string_lossy().to_ascii_lowercase();
            s.starts_with(".env")
                || s.ends_with(".env")
                || matches!(
                    s.as_str(),
                    ".vwt.toml"
                        | ".vwt.local.toml"
                        | ".worktreeinclude"
                        | ".git"
                        | ".hg"
                        | ".jj"
                        | ".svn"
                        | ".worktrees"
                )
                || s.contains("secret")
                || s.contains("credential")
                || s.ends_with(".pem")
                || s.ends_with(".key")
        })
}
/// Verify the tag without following a linked directory or tag.
/// ```
/// assert!(!vibe_wt::ops_trash::has_valid_cachedir_tag(tempfile::tempdir().unwrap().path()));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn has_valid_cachedir_tag(dir: &Path) -> bool {
    let mut buf = [0; 43];
    let tag = dir.join("CACHEDIR.TAG");
    dir_identity(dir).is_ok()
        && file_identity_nofollow(&tag).is_ok()
        && open_regular(&tag, false, None)
            .is_ok_and(|mut f| f.read_exact(&mut buf).is_ok() && &buf == CACHEDIR_TAG_SIGNATURE)
}
/// Link removed without visiting its destination.
/// ```
/// let _link=vibe_wt::ops_trash::EvictedSymlinkRecord{rel_path:"x".into(),target:"y".into()};
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct EvictedSymlinkRecord {
    /// Worktree-relative name.
    pub rel_path: String,
    /// Display form of the target.
    pub target: String,
}
type Id = (u64, u64);
type Chain = Vec<(PathBuf, Id)>;
type Paths = BTreeSet<PathBuf>;
type Snapshot = BTreeMap<PathBuf, FrozenNode>;
#[derive(Debug, Clone, PartialEq, Eq)]
enum FrozenNode {
    Dir(Id),
    File((u64, u64, u64)),
    Link(std::ffi::OsString),
}
#[derive(Debug, Clone)]
enum CacheEvidence {
    CachedirTag,
    StrictDepDir,
    ExplicitRule,
}
#[derive(Debug, Clone)]
struct Directory {
    rel: PathBuf,
    chain: Chain,
    evidence: CacheEvidence,
    snapshot: Snapshot,
}
#[derive(Debug, Clone)]
struct Link {
    record: EvictedSymlinkRecord,
    chain: Chain,
    raw: PathBuf,
}
/// Immutable authority bound to the inspected directory identity.
/// ```
/// let _preview=vibe_wt::ops_trash::PreTrashPlan::planned_evictable_dirs;
/// ```
#[derive(Debug, Clone)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct PreTrashPlan {
    source_identity: Id,
    dirs: Vec<Directory>,
    links: Vec<Link>,
    outside: BTreeSet<String>,
}
impl PreTrashPlan {
    pub(crate) fn retain_links(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.links.retain(|l| keep(&l.record.rel_path));
    }
    /// Predicted surviving files outside Git.
    /// ```
    /// let _preview=vibe_wt::ops_trash::PreTrashPlan::planned_preserved_outside_git;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn planned_preserved_outside_git(&self) -> Vec<String> {
        self.outside
            .iter()
            .filter(|s| {
                !self.dirs.iter().any(|d| Path::new(s).starts_with(&d.rel))
                    && !self.links.iter().any(|l| l.record.rel_path == **s)
            })
            .cloned()
            .collect()
    }
    /// Relative cache roots.
    /// ```
    /// let _dirs=vibe_wt::ops_trash::PreTrashPlan::planned_evictable_dirs;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn planned_evictable_dirs(&self) -> Vec<PathBuf> {
        self.dirs.iter().map(|d| d.rel.clone()).collect()
    }
    /// Standalone links.
    /// ```
    /// let _links=vibe_wt::ops_trash::PreTrashPlan::planned_evictable_symlinks;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn planned_evictable_symlinks(&self) -> Vec<EvictedSymlinkRecord> {
        self.links.iter().map(|l| l.record.clone()).collect()
    }
}
fn capture_git_inventories_raw(repo: &RepoContext, root: &Path) -> WtResult<[Vec<u8>; 4]> {
    let run = |args: &[&str]| {
        let out = repo.git(root, args)?;
        if !out.success || std::str::from_utf8(&out.stdout).is_err() {
            return Err(WtError::Git {
                args: args.join(" "),
                stderr: "failed or non-UTF8 inventory".into(),
                code: out.status_code,
            });
        }
        Ok(out.stdout)
    };
    const READ_ONLY: &str = "--no-optional-locks";
    Ok([
        run(&["ls-files", "-z"])?,
        run(&[READ_ONLY, "status", "--porcelain", "-z", "-uall"])?,
        run(&[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "-z",
        ])?,
        run(&[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ])?,
    ])
}
fn parse(raw: &[u8], status: bool, untracked: &mut Paths) -> WtResult<Paths> {
    let bad = || WtError::Git {
        args: "inventory".into(),
        stderr: "ambiguous path".into(),
        code: None,
    };
    let text = std::str::from_utf8(raw).map_err(|_| bad())?;
    if !text.is_empty() && !text.ends_with('\0') {
        return Err(bad());
    }
    let mut fields = text.split_terminator('\0');
    let mut paths = Paths::new();
    let path = |s: &str| {
        let p = PathBuf::from(s.strip_suffix('/').unwrap_or(s));
        relative(&p).then_some(p).ok_or_else(bad)
    };
    while let Some(row) = fields.next() {
        if !status {
            paths.insert(path(row)?);
            continue;
        }
        let xy = row.get(..2).ok_or_else(bad)?;
        let dest = path(
            row.get(2..)
                .and_then(|s| s.strip_prefix(' '))
                .ok_or_else(bad)?,
        )?;
        if xy == "??" {
            untracked.insert(dest.clone());
        }
        paths.insert(dest);
        if xy.contains(['R', 'C']) {
            paths.insert(path(fields.next().ok_or_else(bad)?)?);
        }
    }
    Ok(paths)
}
fn ancestry(root: &Path, rel: &Path, volume: u64) -> Option<Chain> {
    let mut chain = vec![];
    let mut path = PathBuf::new();
    for part in rel {
        path.push(part);
        let id = dir_identity(&root.join(&path)).ok()?;
        if id.0 != volume {
            return None;
        }
        chain.push((path.clone(), id));
    }
    Some(chain)
}
fn scan(root: &Path, rel: &Path, volume: u64, protected: &Paths) -> Option<Snapshot> {
    let mut nodes = Snapshot::new();
    let mut pending = vec![rel.to_owned()];
    while let Some(dir) = pending.pop() {
        for ent in fs::read_dir(root.join(&dir)).ok()? {
            let child = dir.join(ent.ok()?.file_name());
            if nodes.len() >= MAX_CACHE_SCAN_ENTRIES
                || is_protected_secret_or_config_path(&child)
                || protected.contains(&child)
            {
                return None;
            }
            let p = root.join(&child);
            let m = fs::symlink_metadata(&p).ok()?;
            let node = if is_symlink_or_junction(&m) {
                FrozenNode::Link(fs::read_link(p).ok()?.into_os_string())
            } else if m.is_dir() {
                let id = dir_identity(&p).ok()?;
                if id.0 != volume {
                    return None;
                }
                pending.push(child.clone());
                FrozenNode::Dir(id)
            } else if m.is_file() {
                let id = file_identity_nofollow(&p).ok()?;
                if id.0 != volume {
                    return None;
                }
                FrozenNode::File(id)
            } else {
                return None;
            };
            if nodes.insert(child, node).is_some() {
                return None;
            }
        }
    }
    Some(nodes)
}
/// Freeze deletion candidates using two matching Git inventories.
/// ```
/// let _inspect=vibe_wt::ops_trash::inspect_worktree_before_trash;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn inspect_worktree_before_trash(
    repo: &RepoContext,
    root: &Path,
    explicit_cache_paths: &[String],
) -> WtResult<PreTrashPlan> {
    inspect_worktree_before_trash_with_hook(repo, root, explicit_cache_paths, || {})
}
pub(super) fn inspect_worktree_before_trash_with_hook(
    repo: &RepoContext,
    root: &Path,
    rules: &[String],
    before_recheck: impl FnOnce(),
) -> WtResult<PreTrashPlan> {
    let source_identity = dir_identity(root)?;
    if !repo
        .git_checked(root, &["rev-parse", "--show-prefix"])?
        .is_empty()
    {
        return Err(refused(root, "expected worktree root"));
    }
    let volume = source_identity.0;
    let before = capture_git_inventories_raw(repo, root)?;
    let mut outside = Paths::new();
    let mut protected = parse(&before[0], false, &mut outside)?;
    protected.extend(parse(&before[1], true, &mut outside)?);
    let ignored = parse(&before[2], false, &mut outside)?;
    let mut candidates = parse(&before[3], false, &mut outside)?;
    let strict: Paths = STRICT_DEP_CACHE_DIRS.iter().map(PathBuf::from).collect();
    let explicit: Paths = rules
        .iter()
        .map(PathBuf::from)
        .filter(|p| relative(p))
        .collect();
    candidates.extend(strict.union(&explicit).cloned());
    let mut ordered: Vec<_> = candidates.into_iter().collect();
    ordered.sort_by_key(|p| p.components().count());
    let check = |s: &str| -> WtResult<bool> {
        Ok(repo
            .git(
                root,
                &[
                    "--no-optional-locks",
                    "check-ignore",
                    "--quiet",
                    "--no-index",
                    "--",
                    s,
                ],
            )?
            .status_code
            == Some(0))
    };
    let mut reserved = Vec::<PathBuf>::new();
    let mut dirs = vec![];
    let mut links = vec![];
    for rel in ordered {
        if reserved.iter().any(|p| rel.starts_with(p)) {
            continue;
        }
        let Some(chain) = ancestry(root, &rel, volume) else {
            if strict.contains(&rel) || explicit.contains(&rel) {
                reserved.push(rel)
            }
            continue;
        };
        let evidence = if has_valid_cachedir_tag(&root.join(&rel)) {
            CacheEvidence::CachedirTag
        } else if strict.contains(&rel) {
            CacheEvidence::StrictDepDir
        } else if explicit.contains(&rel) {
            CacheEvidence::ExplicitRule
        } else {
            continue;
        };
        reserved.push(rel.clone());
        if is_protected_secret_or_config_path(&rel)
            || protected.iter().any(|p| p.starts_with(&rel))
            || !check(&format!("{}/", rel.display()))?
        {
            continue;
        }
        if let Some(snapshot) = scan(root, &rel, volume, &protected) {
            dirs.push(Directory {
                rel,
                chain,
                evidence,
                snapshot,
            })
        }
    }
    for rel in &ignored {
        if protected.contains(rel)
            || is_protected_secret_or_config_path(rel)
            || reserved
                .iter()
                .any(|p| p.starts_with(rel) || rel.starts_with(p))
        {
            continue;
        }
        let Some(chain) = ancestry(root, rel.parent().unwrap_or(rel), volume) else {
            continue;
        };
        let p = root.join(rel);
        if fs::symlink_metadata(&p).is_ok_and(|m| is_symlink_or_junction(&m))
            && let Ok(raw) = fs::read_link(&p)
            && check(&rel.to_string_lossy())?
        {
            links.push(Link {
                record: EvictedSymlinkRecord {
                    rel_path: rel.display().to_string(),
                    target: raw.display().to_string(),
                },
                chain,
                raw,
            })
        }
    }
    before_recheck();
    if capture_git_inventories_raw(repo, root)? != before {
        dirs.clear();
        links.clear();
    }
    let outside = outside
        .union(&ignored)
        .filter(|p| !p.starts_with(".git") && *p != Path::new(".env.vwt"))
        .map(|p| p.display().to_string())
        .collect();
    Ok(PreTrashPlan {
        source_identity,
        dirs,
        links,
        outside,
    })
}
#[derive(Default)]
pub(crate) struct ActualEvictionOutcome {
    pub(crate) evicted_dirs: Vec<String>,
    pub(crate) evicted_symlinks: Vec<EvictedSymlinkRecord>,
    pub(crate) bytes: u64,
    pub(crate) preserved_outside_git: Vec<String>,
    pub(crate) eviction_warning: Option<String>,
}
pub(crate) fn evict_confirmed_caches_in_staged_dir(
    root: &Path,
    plan: &PreTrashPlan,
) -> ActualEvictionOutcome {
    let mut out = ActualEvictionOutcome::default();
    let mut kept = plan.outside.clone();
    let volume = plan.source_identity.0;
    let valid = |chain: &Chain| {
        matches!(dir_identity(root),Ok(id) if id==plan.source_identity)&&chain.iter().all(|(p,expected)|matches!(dir_identity(&root.join(p)),Ok(id) if id==*expected&&id.0==volume))
    };
    for l in &plan.links {
        let p = root.join(&l.record.rel_path);
        if valid(&l.chain)
            && fs::symlink_metadata(&p).is_ok_and(|m| is_symlink_or_junction(&m))
            && matches!(fs::read_link(&p),Ok(t) if t.as_os_str()==l.raw.as_os_str())
            && nofollow::unlink_symlink_or_junction(&p).is_ok()
        {
            kept.remove(&l.record.rel_path);
            out.evicted_symlinks.push(l.record.clone())
        }
    }
    for d in &plan.dirs {
        let p = root.join(&d.rel);
        if !valid(&d.chain)
            || (matches!(d.evidence, CacheEvidence::CachedirTag) && !has_valid_cachedir_tag(&p))
            || scan(root, &d.rel, volume, &Paths::new()).as_ref() != Some(&d.snapshot)
        {
            continue;
        }
        match ledger::dispose_subtree(&p, volume, &mut out.bytes) {
            Ok(()) => {
                out.evicted_dirs.push(d.rel.display().to_string());
                kept.retain(|s| !Path::new(s).starts_with(&d.rel));
            }
            Err(e) => {
                let mut msg = e.to_string();
                msg.truncate(msg.floor_char_boundary(256));
                out.eviction_warning = Some(msg);
                kept.retain(|s|!Path::new(s).starts_with(&d.rel)||!matches!(fs::symlink_metadata(root.join(s)),Err(e) if e.kind()==io::ErrorKind::NotFound));
            }
        }
    }
    out.preserved_outside_git = kept.into_iter().collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected() {
        for s in [
            ".envrc",
            "x/.ENV-prod",
            ".env.local",
            "../escape",
            "/absolute",
            "x/./y",
            "foo.pem",
            "nested/.git/x",
            "a/credentials",
        ] {
            assert!(is_protected_secret_or_config_path(Path::new(s)));
        }
    }
    #[test]
    fn committed_inventory_drift() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        let git = |args: &[&str]| assert!(crate::git::run_git(p, args, &[], None).unwrap().success);
        git(&["init", "-q"]);
        let repo = RepoContext::discover(p).unwrap();
        fs::write(p.join(".gitignore"), "node_modules/\n").unwrap();
        git(&["add", ".gitignore"]);
        let commit = || {
            git(&[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "commit",
                "-qm",
                "snapshot",
            ])
        };
        commit();
        fs::create_dir(p.join("node_modules")).unwrap();
        fs::write(p.join("node_modules/x"), "x").unwrap();
        assert_eq!(
            inspect_worktree_before_trash(&repo, p, &[])
                .unwrap()
                .dirs
                .len(),
            1
        );
        let plan = inspect_worktree_before_trash_with_hook(&repo, p, &[], || {
            git(&["add", "-f", "node_modules/x"]);
            commit();
        })
        .unwrap();
        assert!(plan.dirs.is_empty());
        assert!(
            repo.git_checked(p, &["status", "--porcelain"])
                .unwrap()
                .is_empty()
        );
    }
    #[cfg(unix)]
    #[test]
    fn ancestry_before_tag() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let ext = root.join("external");
        fs::create_dir_all(ext.join("cache")).unwrap();
        fs::write(ext.join("cache/CACHEDIR.TAG"), CACHEDIR_TAG_SIGNATURE).unwrap();
        std::os::unix::fs::symlink(ext, root.join("link")).unwrap();
        assert!(ancestry(root, Path::new("link/cache"), dir_identity(root).unwrap().0).is_none());
    }
}
