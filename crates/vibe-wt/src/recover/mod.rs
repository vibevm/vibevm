//! Resolve a missing physical working directory before repository dispatch.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use crate::{
    RepoRegistry, WtCommand, WtEnv, WtError, WtResult,
    git::{parse_worktree_porcelain_z, run_git},
    shell::write_cd_directive,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The startup dispatcher must not continue a mutating command after recovery.
/// ```
/// use vibe_wt::recover::Verdict;
/// assert!(matches!(Verdict::RecoverAndStop("repo".into()),Verdict::RecoverAndStop(_)));
/// ```
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "verdict", content = "path", rename_all = "snake_case")]
pub enum Verdict {
    Ready(PathBuf),
    Recovered(PathBuf),
    RecoverAndStop(PathBuf),
}
fn bad(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "cwd".into(),
        reason: reason.into(),
    }
}
fn directory(p: &Path) -> io::Result<()> {
    if fs::metadata(p)?.is_dir() {
        Ok(())
    } else {
        Err(io::Error::from(io::ErrorKind::NotADirectory))
    }
}
fn deleted(e: &io::Error) -> bool {
    #[cfg(unix)]
    {
        matches!(e.raw_os_error(), Some(libc::ENOENT | libc::ESTALE))
    }
    #[cfg(windows)]
    {
        matches!(e.raw_os_error(), Some(2 | 3 | 303))
    }
    #[cfg(not(any(unix, windows)))]
    {
        e.kind() == io::ErrorKind::NotFound
    }
}
fn identity(p: &Path) -> Option<PathBuf> {
    let o = run_git(
        p,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        &[],
        None,
    )
    .ok()?;
    if !o.success {
        return None;
    }
    let s = std::str::from_utf8(&o.stdout)
        .ok()?
        .trim_end_matches(['\r', '\n']);
    fs::canonicalize(s).ok()
}
fn choose(p: &Path, hints: &[&Path], expected: Option<&Path>, trusted: bool) -> Option<PathBuf> {
    let common = identity(p)?;
    if expected.is_some_and(|s| fs::canonicalize(s).ok().as_ref() != Some(&common)) {
        return None;
    }
    let mut o = run_git(p, &["worktree", "list", "--porcelain", "-z"], &[], None).ok()?;
    if !o.success && o.status_code == Some(129) {
        o = run_git(p, &["worktree", "list", "--porcelain"], &[], None).ok()?;
    }
    if !o.success {
        return None;
    }
    let trees = parse_worktree_porcelain_z(&o.stdout);
    // A pruned linked checkout may no longer be present in Git's worktree list.
    // Its slot is only evidence of membership; it is never a cd destination.
    let recorded_slot = !trusted
        && std::fs::read_to_string(common.join("vwt/state.toml"))
            .ok()
            .and_then(|s| toml::from_str::<crate::SlotState>(&s).ok())
            .is_some_and(|state| {
                state.allocations.iter().any(|slot| {
                    slot.path.is_absolute() && hints.iter().any(|p| p.starts_with(&slot.path))
                })
            });
    if !trusted
        && !recorded_slot
        && !trees
            .iter()
            .any(|t| !t.is_bare && hints.iter().any(|h| h.starts_with(&t.path)))
    {
        return None;
    }
    let mut live = trees
        .iter()
        .filter(|t| {
            !t.is_bare
                && !t.is_prunable
                && directory(&t.path).is_ok()
                && identity(&t.path).as_ref() == Some(&common)
                && run_git(&t.path, &["rev-parse", "--show-toplevel"], &[], None).is_ok_and(|r| {
                    r.success
                        && fs::canonicalize(r.stdout_trimmed()).ok()
                            == fs::canonicalize(&t.path).ok()
                })
        })
        .collect::<Vec<_>>();
    // Stable sort leaves Git's primary-first order intact when no ancestor survives.
    live.sort_by_key(|t| {
        std::cmp::Reverse(if hints.iter().any(|h| h.starts_with(&t.path)) {
            t.path.components().count()
        } else {
            0
        })
    });
    live.first().map(|t| t.path.clone())
}

/// Resolve explicit `-C` or physical cwd; emit a raw shell directive only for recovery.
/// `session_common` may hold a previously verified common-dir from this shell session.
/// ```
/// use clap::Parser;
/// use vibe_wt::{WtCli,WtEnv,recover::{resolve,Verdict}};
/// let d=tempfile::tempdir()?; let cmd=WtCli::try_parse_from(["vwt","recover"])?;
/// assert_eq!(resolve(Some(d.path()),&WtEnv::empty(),None,&cmd.command,false)?,Verdict::Ready(d.path().into()));
/// # Ok::<(),Box<dyn std::error::Error>>(())
/// ```
pub fn resolve(
    chdir: Option<&Path>,
    env: &WtEnv,
    session_common: Option<&Path>,
    cmd: &WtCommand,
    json: bool,
) -> WtResult<Verdict> {
    if let Some(p) = chdir.filter(|p| p.is_absolute()) {
        directory(p).map_err(|e| WtError::io(p, e))?;
        // An explicit rescue from a dead directory must also move the parent shell.
        if matches!(cmd, WtCommand::Recover)
            && std::env::current_dir()
                .and_then(|d| directory(&d))
                .is_err_and(|e| deleted(&e))
        {
            let dest = choose(p, &[p], None, true)
                .ok_or_else(|| bad("-C must identify a repository with a live checkout"))?;
            if let Some(file) = &env.directive_cd_file {
                write_cd_directive(file, &dest)?;
            }
            if !json {
                eprintln!("vwt: recovered to {}", dest.display());
            }
            return Ok(Verdict::Recovered(dest));
        }
        return Ok(Verdict::Ready(p.into()));
    }
    match std::env::current_dir().and_then(|p| directory(&p).map(|()| p)) {
        Ok(cwd) => {
            let p = chdir.map_or_else(|| cwd.clone(), |d| cwd.join(d));
            directory(&p).map_err(|e| WtError::io(&p, e))?;
            return Ok(Verdict::Ready(p));
        }
        Err(e) if !deleted(&e) || chdir.is_some() => return Err(WtError::io(".", e)),
        Err(_) => (),
    }
    let hints: Vec<_> = [env.shell_cwd.as_deref(), env.pwd.as_deref()]
        .into_iter()
        .flatten()
        .filter(|p| p.is_absolute())
        .collect();
    let mut destination = None;
    for &hint in &hints {
        for ancestor in hint.ancestors() {
            match directory(ancestor) {
                Ok(()) => {
                    destination = choose(ancestor, &[hint], None, false);
                    break;
                }
                Err(e) if deleted(&e) => continue,
                Err(e) => return Err(WtError::io(ancestor, e)),
            }
        }
        if destination.is_some() {
            break;
        }
    }
    for hint in [env.repo_root_hint.as_deref(), session_common]
        .into_iter()
        .flatten()
        .filter(|p| p.is_absolute())
    {
        if destination.is_none() {
            destination = choose(hint, &hints, None, true)
        }
    }
    if destination.is_none()
        && let Some(file) = env.repos_registry_path()
    {
        let mut candidates = std::collections::BTreeSet::new();
        for entry in RepoRegistry::load(&file)?.repos {
            if entry.git_common_dir.is_absolute()
                && let Some(p) = choose(
                    &entry.git_common_dir,
                    &hints,
                    Some(&entry.git_common_dir),
                    false,
                )
            {
                candidates.insert(p);
            }
        }
        if candidates.len() == 1 {
            destination = candidates.pop_first()
        }
    }
    let p = destination.ok_or_else(|| {
        bad("no verified surviving worktree; use vwt -C <absolute-live-checkout> recover")
    })?;
    if let Some(f) = &env.directive_cd_file {
        write_cd_directive(f, &p)?
    }
    let read_only = matches!(
        cmd,
        WtCommand::Recover | WtCommand::List(_) | WtCommand::Df(_) | WtCommand::Statusline(_)
    ) || matches!(cmd, WtCommand::Family(f) if !f.is_mutation())
        || matches!(cmd, WtCommand::Branch(b) if !b.is_mutation());
    if !json {
        eprintln!(
            "vwt: working directory was deleted; recovered to {}{}",
            p.display(),
            if read_only {
                ""
            } else {
                "; command not run. Review the destination and retry."
            }
        )
    }
    Ok(if read_only {
        Verdict::Recovered(p)
    } else {
        Verdict::RecoverAndStop(p)
    })
}
