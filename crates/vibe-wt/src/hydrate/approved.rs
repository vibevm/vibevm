#![deny(unsafe_code)]
use super::*;
use crate::recipe::{invalid, storage::guard};
/// Expand only the frozen leaves, never enumerate an approved directory recursively.
pub(super) fn select(
    repo: &RepoContext,
    src: &Path,
    dst: &Path,
    cfg: &ResolvedConfig,
    protected: &ProtectionManifest,
    nested: &[PathBuf],
    candidates: Vec<PathBuf>,
) -> WtResult<Vec<PathBuf>> {
    let Some(files) = &cfg.approved_files else {
        return Ok(candidates);
    };
    let mut selected = vec![];
    for p in files {
        let name = p.to_str().ok_or_else(|| invalid("non-UTF8 selection"))?;
        if name.is_empty()
            || name.contains(['\\', ':', '\0'])
            || name.split('/').any(|s| matches!(s, "" | "." | ".."))
        {
            return Err(invalid("unsafe approved path"));
        }
        if name.split('/').any(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                ".git"
                    | ".vibe"
                    | ".vwt.toml"
                    | ".vwt.local.toml"
                    | ".worktreeinclude"
                    | ".gitmodules"
                    | ".gitignore"
                    | ".gitattributes"
                    | ".task-folder.json"
                    | "node_modules"
            )
        }) || !candidates.iter().any(|c| p.starts_with(c))
            || collides(protected, p)
            || is_excluded_rel_path(p, src, nested)
        {
            continue;
        }
        let source = src.join(p);
        let target = dst.join(p);
        guard(&source)?;
        guard(&target)?;
        if !source.is_file() || target.try_exists().map_err(|e| WtError::io(&target, e))? {
            continue;
        }
        for parent in p.ancestors().skip(1).filter(|a| !a.as_os_str().is_empty()) {
            for root in [src, dst] {
                let git = root.join(parent).join(".git");
                if !matches!(git.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
                {
                    return Err(invalid("nested checkout"));
                }
            }
        }
        let ignored = repo.git(src, &["check-ignore", "-q", "--", name])?;
        if ignored.status_code == Some(1) {
            continue;
        }
        if !ignored.success {
            return Err(invalid("cannot verify ignored source"));
        }
        if !repo
            .git_checked(dst, &["--literal-pathspecs", "ls-files", "-z", "--", name])?
            .is_empty()
        {
            continue;
        }
        if matches!(
            resolve_rule_mode(p, &cfg.hydrate, cfg.default_link_mode),
            LinkMode::Hardlink | LinkMode::Symlink
        ) {
            return Err(invalid(
                "shared link modes are not permitted for approved files",
            ));
        }
        selected.push(p.clone());
    }
    Ok(selected)
}
