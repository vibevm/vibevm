#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use crate::{
    ops_advance::obstruction::check_target_worktree_obstructions as obstructions,
    ops_remove::gates, ops_trash::dir_identity_nofollow as identity,
};
use std::{collections::BTreeMap, fs};
pub(super) fn commit(repo: &RepoContext, oid: &str) -> WtResult<()> {
    if !matches!(oid.len(), 40 | 64)
        || !oid.bytes().all(|b| b.is_ascii_hexdigit())
        || repo.git_checked(
            &repo.git_common_dir,
            &["rev-parse", "--verify", &format!("{oid}^{{commit}}")],
        )? != oid
    {
        return Err(err("invalid commit"));
    }
    Ok(())
}
pub(crate) fn verify_payload(repo: &RepoContext, p: &Path, from: &str, to: &str) -> WtResult<()> {
    commit(repo, to)?;
    obstructions(repo, p, from, to)?;
    let read = |args: &[&str]| {
        let out = repo.git(&repo.git_common_dir, args)?;
        if !out.success {
            return Err(err("cannot read tree or blob"));
        }
        Ok(out.stdout)
    };
    let diff = String::from_utf8(read(&[
        "diff-tree",
        "-r",
        "--no-commit-id",
        "--name-only",
        "-z",
        from,
        to,
    ])?)
    .map_err(err)?;
    let tree = String::from_utf8(read(&["ls-tree", "-r", "-z", from])?).map_err(err)?;
    let mut entries = BTreeMap::new();
    for row in tree.split_terminator('\0') {
        let (h, name) = row.split_once('\t').ok_or_else(|| err("invalid tree"))?;
        let mut parts = h.split_whitespace();
        entries.insert(
            name,
            (
                need(parts.next())?,
                need(parts.next())?,
                need(parts.next())?,
            ),
        );
    }
    for rel in diff.split_terminator('\0') {
        let Some(&(mode, _, oid)) = entries.get(rel) else {
            continue;
        };
        let path = p.join(rel);
        let mut parent = path.parent();
        while let Some(d) = parent {
            if d == p {
                break;
            }
            identity(d)?;
            parent = d.parent();
        }
        let m = fs::symlink_metadata(&path).map_err(|e| WtError::io(&path, e))?;
        let bytes = match mode {
            "120000" if m.is_symlink() => fs::read_link(&path)
                .map_err(err)?
                .as_os_str()
                .as_encoded_bytes()
                .to_vec(),
            "100644" | "100755" if m.is_file() => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if (m.permissions().mode() & 0o111 != 0) != (mode == "100755") {
                        return Err(err("executable bit changed"));
                    }
                }
                fs::read(&path).map_err(err)?
            }
            _ => return Err(err("staged file type changed")),
        };
        if read(&["cat-file", "blob", oid])? != bytes {
            return Err(err(format!("staged file changed: {rel}")));
        }
    }
    Ok(())
}
pub(super) fn tip(repo: &RepoContext, b: &str) -> WtResult<Option<String>> {
    validate_branch_name(b)?;
    let name = format!("refs/heads/{b}");
    if repo
        .git(&repo.git_common_dir, &["symbolic-ref", "-q", &name])?
        .success
    {
        return Err(err("symbolic branch"));
    }
    ops_merge::resolve_ref_commit(repo, &name)
}
pub(super) fn cas(repo: &RepoContext, b: &str, from: &str, to: &str) -> WtResult<()> {
    repo.git_checked(
        &repo.git_common_dir,
        &[
            "update-ref",
            "--no-deref",
            &format!("refs/heads/{b}"),
            to,
            from,
        ],
    )?;
    Ok(())
}
pub(super) type Checkout = (PathBuf, PathBuf, (u64, u64));
fn verify_checkout_still_attached_to_branch(
    repo: &RepoContext,
    paths: &Paths,
    p: &Path,
    b: &str,
    expected: Option<&Checkout>,
    owns: bool,
) -> WtResult<Checkout> {
    let c = &repo.git_common_dir;
    let path = canonicalize_with_parents(p);
    if !owns {
        lease::ensure_unleased_strict_readonly(c, p, "wait for worktree release")?
    } else if !paths.contains(&path) {
        return Err(err("checkout not leased"));
    }
    let admin = if gates::is_main_worktree(repo, p) {
        if identity(&path.join(".git"))? != identity(c)?
            || gates::resolve_worktree_git_dir(repo, p)? != canonicalize_with_parents(c)
        {
            return Err(err("invalid primary checkout"));
        }
        canonicalize_with_parents(c)
    } else {
        gates::verify_ownership_backlink(repo, p)?.wt_admin_dir
    };
    let checkout = (path, admin.clone(), identity(&admin)?);
    if expected.is_some_and(|x| *x != checkout)
        || gates::git_operation_in_progress(&admin).is_some()
        || repo.git_checked(p, &["symbolic-ref", "-q", "HEAD"])? != format!("refs/heads/{b}")
    {
        return Err(err(format!("checkout changed for {b}")));
    }
    Ok(checkout)
}
pub(super) fn open(repo: &RepoContext, b: &str) -> WtResult<Option<PathBuf>> {
    let mut paths = repo
        .list_worktrees()?
        .into_iter()
        .filter(|w| w.branch.as_deref() == Some(b))
        .map(|w| w.path);
    let p = paths.next();
    if paths.next().is_some() {
        return Err(err("multiple branch checkouts"));
    }
    Ok(p)
}
pub(super) struct Side<'a> {
    pub b: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub target: bool,
}
impl<'a> Side<'a> {
    pub(super) fn new(e: &'a JournalEntry, target: bool) -> WtResult<Self> {
        let (b, from, to) = if target {
            (&e.target_branch, &e.target_after_oid, &e.target_before_oid)
        } else {
            (&e.branch, &e.after_oid, &e.before_oid)
        };
        Ok(Self {
            b: need(b.as_deref())?,
            from: need(from.as_deref())?,
            to: need(to.as_deref())?,
            target,
        })
    }
    pub(super) fn preflight(
        &self,
        repo: &RepoContext,
        paths: &Paths,
        owns: bool,
    ) -> WtResult<Option<Checkout>> {
        commit(repo, self.to)?;
        if tip(repo, self.b)?.as_deref() != Some(self.from) {
            return Err(err(format!("branch {} diverged", self.b)));
        }
        open(repo, self.b)?
            .map(|p| {
                let co =
                    verify_checkout_still_attached_to_branch(repo, paths, &p, self.b, None, owns)?;
                self.safe(repo, &p, false)?;
                Ok(co)
            })
            .transpose()
    }
    fn safe(&self, repo: &RepoContext, p: &Path, after_cas: bool) -> WtResult<()> {
        if after_cas {
            if !repo.git(p, &["diff-files", "--quiet"])?.success {
                return Err(err("dirty interrupted checkout"));
            }
        } else if self.target {
            ops_merge::check_target_worktree_non_overlapping(repo, p, self.from, self.to)?
        } else if !gates::dirty_files_porcelain_z(repo, p)?.is_empty() {
            return Err(err("dirty source checkout"));
        }
        obstructions(repo, p, self.from, self.to)
    }
    pub(super) fn apply(
        &self,
        repo: &RepoContext,
        paths: &Paths,
        expected: Option<&Checkout>,
        resume: bool,
        stop: bool,
        rolled: &mut bool,
    ) -> WtResult<()> {
        let p = open(repo, self.b)?;
        if p.as_ref() != expected.map(|x| &x.0) {
            return Err(err("checkout attachment changed"));
        }
        if let Some(p) = &p {
            verify_checkout_still_attached_to_branch(repo, paths, p, self.b, expected, true)?;
        }
        let cur = tip(repo, self.b)?;
        let changed = cur.as_deref() == Some(self.from);
        if changed {
            if let Some(p) = &p {
                self.safe(repo, p, false)?
            }
            cas(repo, self.b, self.from, self.to)?;
            if stop {
                return Err(err("interrupted after CAS"));
            }
        } else if resume && cur.as_deref() == Some(self.to) {
            if let Some(p) = &p {
                let idx = repo.git_checked(p, &["write-tree"])?;
                let tree =
                    |oid: &str| repo.git_checked(p, &["rev-parse", &format!("{oid}^{{tree}}")]);
                if idx == tree(self.to)? {
                    return Ok(());
                }
                if idx != tree(self.from)? {
                    return Err(err("diverged index"));
                }
                self.safe(repo, p, true)?;
            }
        } else {
            return Err(err(format!("branch {} diverged", self.b)));
        }
        if let Some(p) = &p
            && let Err(e) = sync_tree(repo, p, self.from, self.to)
        {
            if changed {
                cas(repo, self.b, self.to, self.from)?;
                *rolled = true;
            }
            return Err(e);
        }
        Ok(())
    }
}
pub(super) fn rewind(
    repo: &RepoContext,
    paths: &Paths,
    e: &JournalEntry,
    dry: bool,
) -> WtResult<()> {
    let side = Side::new(e, e.verb == Advance)?;
    let co = side.preflight(repo, paths, !dry)?;
    if !dry {
        side.apply(repo, paths, co.as_ref(), false, false, &mut false)?
    }
    Ok(())
}
