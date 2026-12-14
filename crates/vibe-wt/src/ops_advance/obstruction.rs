//! Protect ignored data that a two-tree checkout could otherwise remove.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::{Path, RepoContext, WtError, WtResult, pre};
use std::{collections::BTreeMap, fs, path::Component};
type Entries = BTreeMap<String, &'static str>;
fn encoding(root: &Path) -> WtError {
    pre(format!(
        "target worktree `{}` contains non-UTF-8 path in advance transition",
        root.display()
    ))
}
fn records(repo: &RepoContext, root: &Path, args: &[&str]) -> WtResult<String> {
    let out = repo.git(root, args)?;
    if !out.success {
        return Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).trim().into(),
            code: out.status_code,
        });
    }
    Ok(std::str::from_utf8(&out.stdout)
        .map_err(|_| encoding(root))?
        .to_owned())
}
fn entries(repo: &RepoContext, oid: &str) -> WtResult<Entries> {
    let mut entries = Entries::new();
    for record in records(
        repo,
        &repo.git_common_dir,
        &["ls-tree", "-r", "-t", "-z", oid],
    )?
    .split_terminator('\0')
    {
        let (header, path) = record
            .split_once('\t')
            .ok_or_else(|| pre("invalid ls-tree record"))?;
        let kind = match header.split_whitespace().nth(1) {
            Some("tree") => "tree",
            Some("blob" | "commit") => "leaf",
            _ => return Err(pre("unknown tree entry type")),
        };
        entries.insert(path.into(), kind);
    }
    Ok(entries)
}
fn descendants(root: &Path, rel: &str, old: &Entries) -> WtResult<()> {
    let mut pending = vec![rel.to_owned()];
    while let Some(dir) = pending.pop() {
        let path = root.join(&dir);
        for item in fs::read_dir(&path).map_err(|e| WtError::io(&path, e))? {
            let item = item.map_err(|e| WtError::io(&path, e))?;
            let name = item.file_name();
            let name = name.to_str().ok_or_else(|| encoding(root))?;
            let sub = format!("{dir}/{name}");
            let Some(kind) = old.get(&sub) else {
                return Err(pre(format!(
                    "target worktree `{}` has untracked or ignored descendant `{sub}` inside tracked directory `{rel}` replaced by incoming file",
                    root.display()
                )));
            };
            let meta =
                fs::symlink_metadata(item.path()).map_err(|e| WtError::io(item.path(), e))?;
            if meta.is_dir() && !meta.is_symlink() {
                if *kind != "tree" {
                    return Err(pre(format!("unexpected directory at `{sub}`")));
                }
                pending.push(sub);
            } else if *kind == "tree" {
                return Err(pre(format!("unexpected non-directory at `{sub}`")));
            }
        }
    }
    Ok(())
}
pub(crate) fn check_target_worktree_obstructions(
    repo: &RepoContext,
    root: &Path,
    old_oid: &str,
    new_oid: &str,
) -> WtResult<()> {
    let old = entries(repo, old_oid)?;
    let new = entries(repo, new_oid)?;
    let changed = records(
        repo,
        &repo.git_common_dir,
        &["diff", "--name-only", "-z", old_oid, new_oid],
    )?;
    for rel in changed
        .split_terminator('\0')
        .filter(|p| new.get(*p) == Some(&"leaf"))
    {
        let mut anc = String::new();
        for part in rel.split('/') {
            let mut parts = Path::new(part).components();
            if !matches!(parts.next(),Some(Component::Normal(n)) if n==part)
                || parts.next().is_some()
            {
                return Err(pre(format!("unsafe incoming path `{rel}`")));
            }
            if !anc.is_empty() {
                anc.push('/')
            }
            anc.push_str(part);
            let path = root.join(&anc);
            let meta = match fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(WtError::io(path, e)),
            };
            let directory = meta.is_dir() && !meta.is_symlink();
            if anc != rel {
                if !directory {
                    return Err(pre(format!(
                        "target worktree `{}` has symlink or non-directory path `{anc}` obstructing incoming `{rel}`",
                        root.display()
                    )));
                }
                continue;
            }
            match old.get(rel).copied() {
                None => {
                    return Err(pre(format!(
                        "target worktree `{}` has untracked or ignored path `{rel}` on disk that would be overwritten by `vwt advance`",
                        root.display()
                    )));
                }
                Some("tree") if directory => descendants(root, rel, &old)?,
                Some("leaf") if !directory => {}
                _ => return Err(pre(format!("unexpected file type obstructing `{rel}`"))),
            }
        }
    }
    Ok(())
}
