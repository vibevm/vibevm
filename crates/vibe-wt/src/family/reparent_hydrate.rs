//! Reparenting: pin, rescan, stage privately and install without replacement.
#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::{remove_plan::Plan, *};
use crate::{
    borrow_guard::*, ops_remove::ReparentMissingNotice, ops_trash::dir_identity_nofollow as dir_id,
    *,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Component, Path, PathBuf},
};
use vibe_reflink::{LinkMode, is_symlink_or_junction as link};
type Id = (u64, u64);
fn link_id(p: &Path) -> WtResult<Id> {
    let m = fs::symlink_metadata(p).map_err(|e| WtError::io(p, e))?;
    if !link(&m) {
        return Err(invalid(format!("expected symlink at {}", p.display())));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((m.dev(), m.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let f = fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(0x02200000)
            .open(p)
            .map_err(|e| WtError::io(p, e))?;
        let (a, b, _) = crate::ops_trash::link_identity(&f, p)?;
        Ok((a, b))
    }
}
fn create_symlink_noreplace(target: &Path, dst: &Path, dir: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        let _ = dir;
        std::os::unix::fs::symlink(target, dst)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::*;
        if !dir {
            return symlink_file(target, dst);
        }
        match symlink_dir(target, dst) {
            Err(e) if e.raw_os_error() == Some(1314) => {
                vibe_reflink::create_dir_junction(target, dst).map_err(io::Error::other)
            }
            r => r,
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PinnedBorrowerLink {
    pub(crate) borrower_worktree: PathBuf,
    rel: PathBuf,
    branch: Option<String>,
    id: Id,
    raw: PathBuf,
    resolved: PathBuf,
    mode: LinkMode,
    donor: Option<(PathBuf, Id)>,
    nested: Vec<PathBuf>,
    eligible: bool,
}
impl PinnedBorrowerLink {
    fn path(&self) -> PathBuf {
        self.borrower_worktree.join(&self.rel)
    }
    fn check(&self, p: &Path) -> WtResult<()> {
        if link_id(p)? != self.id || fs::read_link(p).map_err(|e| WtError::io(p, e))? != self.raw {
            return Err(invalid(format!("borrower changed at {}", p.display())));
        }
        Ok(())
    }
    fn verify(&self) -> WtResult<()> {
        let p = self.path();
        for parent in p
            .ancestors()
            .skip(1)
            .take_while(|a| a.starts_with(&self.borrower_worktree))
        {
            dir_id(parent)?;
        }
        self.check(&p)?;
        if git::canonicalize_with_parents(&p) != self.resolved {
            return Err(invalid("borrower resolution changed"));
        }
        Ok(())
    }
    fn source(&self, removing: &Path, stage: Option<&Path>) -> WtResult<Option<PathBuf>> {
        let Some((root, id)) = &self.donor else {
            return Ok(None);
        };
        if dir_id(root)? != *id {
            return Err(invalid("surviving donor changed"));
        }
        let src = root.join(&self.rel);
        let mut visited = BTreeSet::new();
        let mut queue = vec![(src.clone(), stage.map(Path::to_owned))];
        while let Some((p, dst)) = queue.pop() {
            let explicit = self.mode == LinkMode::Symlink;
            if !validate_donor_path_all_hops(root, &p, removing, &self.nested)? {
                if explicit || p == src {
                    return Ok(None);
                }
                continue;
            }
            let m = fs::metadata(&p).map_err(|e| WtError::io(&p, e))?;
            if m.is_dir() {
                if !explicit && link(&fs::symlink_metadata(&p).map_err(|e| WtError::io(&p, e))?) {
                    if p == src {
                        return Ok(None);
                    }
                    continue;
                }
                if !visited.insert(dir_id(&p.canonicalize().map_err(|e| WtError::io(&p, e))?)?) {
                    continue;
                }
                if let Some(d) = &dst {
                    fs::create_dir(d).map_err(|e| WtError::io(d, e))?
                }
                for child in fs::read_dir(&p).map_err(|e| WtError::io(&p, e))? {
                    let child = child.map_err(|e| WtError::io(&p, e))?;
                    queue.push((
                        child.path(),
                        dst.as_ref().map(|d| d.join(child.file_name())),
                    ))
                }
            } else if m.is_file() {
                if let Some(d) = dst {
                    let real = p.canonicalize().map_err(|e| WtError::io(&p, e))?;
                    vibe_reflink::link_tree(
                        &real,
                        &d,
                        vibe_reflink::LinkOptions::with_link_mode(self.mode),
                        &vibe_reflink::CapabilityCache::new(),
                    )?;
                }
            } else if explicit || p == src {
                return Ok(None);
            }
        }
        Ok(Some(src))
    }
}
fn validate_donor_path_all_hops(
    root: &Path,
    candidate: &Path,
    removing: &Path,
    nested: &[PathBuf],
) -> WtResult<bool> {
    let mut path = candidate.to_owned();
    'hops: for _ in 0..=40 {
        let Ok(rel) = path.strip_prefix(root) else {
            return Ok(false);
        };
        if rel.as_os_str().is_empty() {
            return Ok(false);
        }
        let mut cur = root.to_owned();
        let mut parts = rel.components();
        while let Some(c) = parts.next() {
            match c {
                Component::Normal(s)
                    if !hydrate::BUILTIN_EXCLUDES
                        .iter()
                        .any(|e| s.to_string_lossy().eq_ignore_ascii_case(e)) =>
                {
                    cur.push(s)
                }
                Component::ParentDir if cur != root => {
                    cur.pop();
                    continue;
                }
                Component::CurDir => continue,
                _ => return Ok(false),
            }
            if cur.starts_with(removing) || nested.iter().any(|p| cur.starts_with(p)) {
                return Ok(false);
            }
            match fs::symlink_metadata(&cur) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(e) => return Err(WtError::io(cur, e)),
                Ok(m) if link(&m) => {
                    let raw = fs::read_link(&cur).map_err(|e| WtError::io(&cur, e))?;
                    cur.pop();
                    path = cur.join(raw).join(parts.as_path());
                    continue 'hops;
                }
                _ => (),
            }
        }
        return Ok(cur != root);
    }
    Ok(false)
}
pub(super) fn plan(
    repo: &RepoContext,
    doc: &FamilyDocument,
    root: &FamilyNode,
    hits: Vec<SymlinkBorrower>,
    env: &WtEnv,
) -> WtResult<Vec<PinnedBorrowerLink>> {
    let wts = repo.list_worktrees()?;
    let donor = render::lineage(doc, root)
        .into_iter()
        .rev()
        .skip(1)
        .find_map(|n| {
            wts.iter()
                .find(|w| !w.is_bare && w.path == Path::new(&n.path) && w.path.is_dir())
        })
        .map(|w| git::canonicalize_with_parents(&w.path))
        .map(|p| dir_id(&p).map(|id| (p, id)))
        .transpose()?;
    let nested = wts
        .iter()
        .map(|w| git::canonicalize_with_parents(&w.path))
        .filter(|p| {
            donor
                .as_ref()
                .is_some_and(|(r, _)| p != r && p.starts_with(r))
        })
        .collect::<Vec<_>>();
    hits.into_iter()
        .map(|h| {
            let bw = h.borrower_worktree;
            let rel = h.borrower_rel_path;
            let p = bw.join(&rel);
            let cfg =
                ResolvedConfig::load(repo, Some(&bw), env, &config::CliConfigOverrides::default())?;
            let mode = hydrate::resolve_rule_mode(&rel, &cfg.hydrate, cfg.default_link_mode);
            let mut pin = PinnedBorrowerLink {
                borrower_worktree: bw,
                rel,
                branch: h.borrower_branch,
                id: link_id(&p)?,
                raw: fs::read_link(&p).map_err(|e| WtError::io(&p, e))?,
                resolved: git::canonicalize_with_parents(&p),
                mode,
                donor: donor.clone(),
                nested: nested.clone(),
                eligible: false,
            };
            pin.verify()?;
            pin.eligible = pin.source(&h.donor_worktree, None)?.is_some();
            Ok(pin)
        })
        .collect()
}
pub(crate) fn notices(pins: &[PinnedBorrowerLink]) -> (Vec<String>, Vec<ReparentMissingNotice>) {
    let mut ok = vec![];
    let mut missing = vec![];
    for p in pins {
        let rel_path = p.rel.display().to_string();
        if p.eligible {
            ok.push(rel_path)
        } else {
            missing.push(ReparentMissingNotice {
                child_worktree_path: p.borrower_worktree.clone(),
                child_branch: p.branch.clone(),
                rel_path,
                reason: "missing or ineligible in surviving parent".into(),
                remedy: format!(
                    "run `vwt -C {} init` to re-initialize if needed",
                    p.borrower_worktree.display()
                ),
            })
        }
    }
    (ok, missing)
}

#[derive(PartialEq, Eq)]
pub(super) enum InstalledEntry {
    Pending,
    Dir(Id),
    File((u64, u64, u64), [u8; 32]),
    Symlink(Id, PathBuf),
}
pub(super) type Manifest = BTreeMap<PathBuf, InstalledEntry>;
pub(super) fn payload(src: &Path, dst: Option<&Path>, out: &mut Manifest) -> WtResult<()> {
    let mut queue = vec![PathBuf::new()];
    while let Some(rel) = queue.pop() {
        let at = |root: &Path| {
            if rel.as_os_str().is_empty() {
                root.to_owned()
            } else {
                root.join(&rel)
            }
        };
        let p = at(src);
        let d = at(dst.unwrap_or(src));
        let m = fs::symlink_metadata(&p).map_err(|e| WtError::io(&p, e))?;
        if link(&m) || !(m.is_dir() || m.is_file()) {
            return Err(invalid("unexpected payload entry"));
        }
        #[cfg(test)]
        if dst.is_some() && out.len() == 2 {
            super::remove_exec::inject(4);
        }
        if dst.is_some() {
            if m.is_dir() {
                fs::create_dir(&d)
            } else {
                fs::hard_link(&p, &d)
            }
            .map_err(|e| WtError::io(&d, e))?;
            out.insert(rel.clone(), InstalledEntry::Pending);
        }
        let entry = if m.is_dir() {
            for child in fs::read_dir(&p).map_err(|e| WtError::io(&p, e))? {
                queue.push(rel.join(child.map_err(|e| WtError::io(&p, e))?.file_name()))
            }
            queue.sort_by(|a, b| b.cmp(a));
            InstalledEntry::Dir(dir_id(&d)?)
        } else {
            let id = ops_trash::ledger::file_identity_nofollow(&d)?;
            let mut f = fs::File::open(&d).map_err(|e| WtError::io(&d, e))?;
            let mut hash = Sha256::new();
            io::copy(&mut f, &mut hash).map_err(|e| WtError::io(&d, e))?;
            InstalledEntry::File(id, hash.finalize().into())
        };
        out.insert(rel, entry);
    }
    Ok(())
}
pub(super) struct Entry {
    pub(super) hold: tempfile::TempDir,
    pub(super) path: PathBuf,
    pub(super) raw: PathBuf,
    pub(super) dir: bool,
    pub(super) installed: Manifest,
}
impl Entry {
    fn restore(self) -> Option<String> {
        let p = &self.path;
        let q = self.hold.path().join("quarantine");
        let orig = self.hold.path().join("original");
        let mut issues = vec![];
        if !self.installed.is_empty() {
            if let Err(e) = fs::rename(p, &q) {
                let _ = self.hold.keep();
                return Some(format!("{} -> {}: {e}", orig.display(), p.display()));
            }
            if let Some(InstalledEntry::Symlink(id, t)) = self.installed.get(Path::new(""))
                && self.installed.len() == 1
            {
                if !(link_id(&q).is_ok_and(|i| i == *id)
                    && fs::read_link(&q).is_ok_and(|r| r == *t)
                    && fs::remove_file(&q).is_ok())
                {
                    issues.push(format!("retained unverified link {}", q.display()))
                }
            } else {
                let mut actual = Manifest::new();
                let why = if payload(&q, None, &mut actual).is_ok() && actual == self.installed {
                    "quarantined installed payload"
                } else {
                    "quarantined payload modified after creation"
                };
                issues.push(format!("{why}: {}", q.display()))
            }
        }
        #[cfg(test)]
        super::remove_exec::inject(3);
        if let Err(e) = create_symlink_noreplace(&self.raw, p, self.dir) {
            issues.push(format!(
                "restore {} -> {}: {e}",
                orig.display(),
                p.display()
            ))
        }
        if issues.is_empty() {
            None
        } else {
            let _ = self.hold.keep();
            Some(issues.join("; "))
        }
    }
}
#[derive(Default)]
pub(super) struct Rollback(pub(super) Vec<Entry>);
impl Rollback {
    pub(super) fn rollback(self, err: WtError) -> WtError {
        let issues = self
            .0
            .into_iter()
            .rev()
            .filter_map(Entry::restore)
            .collect::<Vec<_>>();
        if issues.is_empty() {
            err
        } else {
            invalid(format!("{err}; {}", issues.join("; ")))
        }
    }
    fn install(
        &mut self,
        pin: &PinnedBorrowerLink,
        removing: &Path,
        roots: &[PathBuf],
    ) -> WtResult<()> {
        let p = pin.path();
        let parent = pin
            .borrower_worktree
            .parent()
            .ok_or_else(|| invalid("missing borrower parent"))?;
        if roots.iter().any(|r| parent.starts_with(r)) {
            return Err(invalid("cannot allocate hold outside worktrees"));
        }
        let hold = tempfile::Builder::new()
            .prefix(".vwt-reparent-hold-")
            .tempdir_in(parent)
            .map_err(|e| WtError::io(parent, e))?;
        let stage = hold.path().join("stage");
        let sym = pin.mode == LinkMode::Symlink;
        let src = pin.source(removing, (!sym && pin.eligible).then_some(stage.as_path()))?;
        if src.is_some() != pin.eligible {
            return Err(invalid("replacement eligibility changed"));
        }
        pin.verify()?;
        let dir = p.is_dir();
        let slot = hold.path().join("original");
        fs::rename(&p, &slot).map_err(|e| WtError::io(&p, e))?;
        if let Err(e) = pin.check(&slot) {
            let _ = hold.keep();
            return Err(invalid(format!("{e}; retained {}", slot.display())));
        }
        self.0.push(Entry {
            hold,
            path: p.clone(),
            raw: pin.raw.clone(),
            dir,
            installed: Manifest::new(),
        });
        let out = &mut self
            .0
            .last_mut()
            .ok_or_else(|| invalid("missing rollback entry"))?
            .installed;
        if let Some(src) = src {
            if sym {
                create_symlink_noreplace(&src, &p, src.is_dir()).map_err(|e| WtError::io(&p, e))?;
                out.insert(PathBuf::new(), InstalledEntry::Pending);
                out.insert(PathBuf::new(), InstalledEntry::Symlink(link_id(&p)?, src));
            } else {
                payload(&stage, Some(&p), out)?
            }
        }
        if let Some((root, id)) = &pin.donor
            && dir_id(root)? != *id
        {
            return Err(invalid("surviving donor changed"));
        }
        Ok(())
    }
}
pub(crate) fn with_staging<T>(
    repo: &RepoContext,
    path: &Path,
    plan: &Plan,
    stage: impl FnOnce() -> WtResult<T>,
) -> WtResult<T> {
    let pins = &plan.reparent_pins;
    if pins.is_empty() {
        return stage();
    }
    let id = dir_id(path)?;
    for pin in pins {
        pin.verify()?
    }
    let hits = find_incoming_symlink_borrowers(repo, &[path.to_owned()], &plan.configured)?;
    if hits
        .iter()
        .map(|h| (&h.borrower_worktree, &h.borrower_rel_path))
        .collect::<BTreeSet<_>>()
        != pins
            .iter()
            .map(|p| (&p.borrower_worktree, &p.rel))
            .collect()
    {
        return Err(invalid("borrower set changed after hooks"));
    }
    let roots = repo
        .list_worktrees()?
        .iter()
        .map(|w| git::canonicalize_with_parents(&w.path))
        .collect::<Vec<_>>();
    let mut rb = Rollback::default();
    for pin in pins {
        if let Err(e) = rb.install(pin, path, &roots) {
            return Err(rb.rollback(e));
        }
    }
    #[cfg(test)]
    super::remove_exec::inject(1);
    match stage() {
        Err(e) if dir_id(path).is_ok_and(|live| live == id) => Err(rb.rollback(e)),
        result => {
            drop(rb);
            #[cfg(test)]
            super::remove_exec::inject(2);
            result
        }
    }
}

#[cfg(all(test, unix))]
#[test]
fn verified_pure_symlink_rollback_cleans_hold() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("link");
    let hold = tempfile::tempdir_in(t.path()).unwrap();
    let root = hold.path().to_owned();
    let raw = PathBuf::from("old");
    let new = PathBuf::from("new");
    create_symlink_noreplace(&raw, &root.join("original"), true).unwrap();
    create_symlink_noreplace(&new, &path, true).unwrap();
    let installed = Manifest::from([(
        PathBuf::new(),
        InstalledEntry::Symlink(link_id(&path).unwrap(), new),
    )]);
    assert!(
        Entry {
            hold,
            path: path.clone(),
            raw: raw.clone(),
            dir: true,
            installed
        }
        .restore()
        .is_none()
    );
    assert_eq!(fs::read_link(path).unwrap(), raw);
    assert!(!root.exists());
}
