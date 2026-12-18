//! Journaled relocation for explicitly released linked worktrees. Never take ownership from an IDE.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
mod verify;
use crate::{
    error::{WtError, WtResult},
    git::RepoContext,
    lock_guard::{refused, require},
    ops_promote::journal,
    ops_remove::gates::{dirty_files_porcelain_z, find_nested_worktree, verify_ownership_backlink},
    slots::{SlotRecord, SlotState},
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};
use vibe_reflink::{
    CapabilityCache, LinkMode, LinkOptions, ProgressSink, TreeRun, link_tree_with, same_volume,
};
/// External ownership must be positively resolved by the caller, independent of `--force`.
/// ```
/// use vibe_wt::ops_relocate::Ownership;
/// assert_ne!(Ownership::Unknown,Ownership::Released);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ownership {
    /// Explicit release from the external owner, not inferred from absence of markers.
    AttestedRelease,
    Released,
    Managed,
    Unknown,
}
#[derive(Serialize, Deserialize)]
struct Move {
    #[serde(default)]
    id: String,
    old: PathBuf,
    new: PathBuf,
    admin: PathBuf,
    slot: Option<SlotRecord>,
    oid: String,
    cross: bool,
    stage: PathBuf,
    trash: PathBuf,
    manifest: String,
    phase: String,
}
fn absent(p: &Path) -> WtResult<bool> {
    match fs::symlink_metadata(p) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(WtError::io(p, e)),
    }
}
fn text(p: &Path) -> WtResult<&str> {
    p.to_str()
        .ok_or_else(|| refused(p, "non-UTF-8 path cannot be passed to Git without loss"))
}
fn ownership(root: &Path, o: Ownership) -> WtResult<()> {
    if o == Ownership::AttestedRelease {
        return Ok(());
    }
    let orca = root.ancestors().any(|a| {
        a.file_name().is_some_and(|s| s == "workspaces")
            && a.parent()
                .and_then(Path::file_name)
                .is_some_and(|s| s == "orca")
    });
    if o != Ownership::Released
        || orca
        || !absent(&root.join(".orca"))?
        || !absent(&root.join(".orca-worktree"))?
    {
        return Err(refused(
            root,
            "Orca/external ownership not released; close terminals and use the owning application's move or handoff workflow, or attest its release with --ownership-released outside Orca (--force cannot override ownership)",
        ));
    }
    Ok(())
}
fn state(common: &Path) -> WtResult<SlotState> {
    let p = common.join("vwt/state.toml");
    if absent(&p)? {
        return Ok(SlotState::default());
    }
    let raw = fs::read_to_string(&p).map_err(|e| WtError::io(&p, e))?;
    toml::from_str(&raw).map_err(|e| refused(&p, format!("invalid slot state: {e}")))
}
fn slots(repo: &RepoContext, m: &Move) -> WtResult<()> {
    let p = repo.git_common_dir.join("vwt/state.toml");
    let _l = journal::lock(&p.with_extension("lock"))?;
    let mut s = state(&repo.git_common_dir)?;
    let old = s.allocations.iter().find(|r| r.path == m.old);
    let new = s.allocations.iter().find(|r| r.path == m.new);
    let target = m.slot.clone().map(|mut r| {
        r.path = m.new.clone();
        r
    });
    if old.is_none() && new == target.as_ref() {
        return Ok(());
    }
    if old != m.slot.as_ref() || new.is_some() {
        return Err(refused(
            &p,
            "slot assignment changed; reconcile registration manually",
        ));
    }
    if let Some(r) = s.allocations.iter_mut().find(|r| r.path == m.old) {
        r.path = m.new.clone();
        journal::save(
            &p,
            toml::to_string(&s)
                .map_err(|e| refused(&p, e.to_string()))?
                .as_bytes(),
        )?;
    }
    Ok(())
}
fn healthy(repo: &RepoContext, m: &Move, root: &Path) -> WtResult<()> {
    if verify_ownership_backlink(repo, root)?.wt_admin_dir != m.admin
        || repo.git_checked(root, &["rev-parse", "--verify", "HEAD"])? != m.oid
        || !dirty_files_porcelain_z(repo, root)?.is_empty()
    {
        return Err(refused(
            root,
            "unexpected checkout or registration; retain both copies and inspect the journal",
        ));
    }
    Ok(())
}
fn phase(p: &Path, m: &mut Move, phase: &str) -> WtResult<()> {
    m.phase = phase.into();
    journal::json(p, m)
}
/// Compute the destination for `--reapply-template` using the current slot, not the next free slot.
/// ```
/// let _resolve = vibe_wt::ops_relocate::template_destination;
/// ```
pub fn template_destination(
    repo: &RepoContext,
    source: &Path,
    cfg: &crate::config::ResolvedConfig,
) -> WtResult<PathBuf> {
    let root = crate::git::canonicalize_with_parents(source);
    let wt = repo
        .list_worktrees()?
        .into_iter()
        .find(|r| r.path == root)
        .ok_or_else(|| refused(source, "not a registered worktree"))?;
    let slot = state(&repo.git_common_dir)?
        .allocations
        .into_iter()
        .find(|r| r.path == root)
        .map(|r| r.slot);
    let args = crate::cli::EvalArgs {
        template: cfg.worktree_path_template.clone(),
        branch: wt.branch,
        slot,
        context: crate::cli::EvalContext::Path,
    };
    let rendered = crate::template::eval_repository_template(
        &args,
        repo,
        &root,
        cfg,
        &serde_json::Value::Null,
    )?;
    let base = if repo.is_hidden_bare {
        &repo.git_common_dir
    } else {
        &repo.repo_root
    };
    Ok(base.join(rendered))
}
/// Relocate into an absent destination. For `--reapply-template`, pass the resolved configured template path as `to`.
/// Rerun with the original absolute paths to resume. `force` is never ownership evidence.
/// ```
/// let _relocate = vibe_wt::ops_relocate::relocate;
/// ```
#[allow(clippy::too_many_arguments)]
pub fn relocate(
    repo: &RepoContext,
    source: &Path,
    to: &Path,
    owner: Ownership,
    dry_run: bool,
    _force: bool,
    wait: Duration,
    progress: Option<&dyn ProgressSink>,
) -> WtResult<serde_json::Value> {
    relocate_with_before_done(repo, source, to, owner, dry_run, wait, progress, || Ok(()))
        .map_err(|err| crate::lock_guard::mutation_error(source, err))
}
#[allow(clippy::too_many_arguments)]
fn transaction(
    repo: &RepoContext,
    source: &Path,
    to: &Path,
    owner: Ownership,
    dry_run: bool,
    wait: Duration,
    progress: Option<&dyn ProgressSink>,
    require: impl Fn(&[(&Path, &Path)], Duration) -> WtResult<()>,
    boundary: impl Fn(&str, &Move) -> WtResult<()>,
) -> WtResult<serde_json::Value> {
    if dry_run && !crate::git::audit::is_preview() {
        return crate::git::audit::without_preview_writes(|| {
            transaction(
                repo, source, to, owner, dry_run, wait, progress, require, boundary,
            )
        });
    }
    let old = crate::git::canonicalize_with_parents(source);
    let parent = to
        .parent()
        .ok_or_else(|| refused(to, "destination needs existing parent"))?
        .canonicalize()
        .map_err(|e| WtError::io(to, e))?;
    let new = parent.join(
        to.file_name()
            .ok_or_else(|| refused(to, "invalid destination"))?,
    );
    ownership(&old, owner)?;
    ownership(&new, owner)?;
    if new.starts_with(&old) || old.starts_with(&new) || new.starts_with(&repo.git_common_dir) {
        return Err(refused(&new, "overlapping or internal destination"));
    }
    let remedy = "wait for the active agent to exit, or keep working in a sibling via `vibe agent <agent> +child`";
    let common = &repo.git_common_dir;
    let mut _endpoint_leases: Vec<crate::lease::MutationLeaseGuard> = Vec::new();
    let mut endpoints = vec![&old, &new];
    endpoints.sort_unstable();
    endpoints.dedup();
    for ep in endpoints {
        if dry_run {
            crate::lease::ensure_unleased_strict_readonly(common, ep, remedy)?;
        } else {
            _endpoint_leases.push(crate::lease::acquire_mutation_lease_guard(
                common, ep, remedy,
            )?);
        }
    }
    let dir = repo.git_common_dir.join("vwt/journal");
    let p = dir.join("relocate.json");
    let _lease = if dry_run {
        None
    } else {
        let l = journal::lease(&repo.git_common_dir)?;
        journal::dir(&dir)?;
        Some(l)
    };
    let prior: Option<Move> = journal::load(&p)?;
    let mut m = if let Some(m) = prior.filter(|m| m.phase != "done") {
        if m.old != old || m.new != new {
            return Err(refused(&p, "resume the journal's original paths first"));
        }
        m
    } else {
        let admin = verify_ownership_backlink(repo, &old)?.wt_admin_dir;
        let wts = repo.list_worktrees()?;
        if !absent(&new)?
            || find_nested_worktree(&old, &wts).is_some()
            || wts
                .iter()
                .any(|r| new.starts_with(&r.path) || r.path.starts_with(&new))
        {
            return Err(refused(
                &new,
                "occupied, nested or registered destination/source",
            ));
        }
        require(&[(&old, &admin)], wait)?;
        if !dirty_files_porcelain_z(repo, &old)?.is_empty() {
            return Err(refused(&old, "commit or stash dirty changes first"));
        }
        let cross = !same_volume(&old, &parent).map_err(|e| refused(&old, e.to_string()))?;
        let id = format!(
            "{}-{}",
            chrono::Utc::now().format("%Y%m%d%H%M%S%.9f"),
            std::process::id()
        );
        let slot = state(&repo.git_common_dir)?
            .allocations
            .into_iter()
            .find(|r| r.path == old);
        let trash = old
            .parent()
            .ok_or_else(|| refused(&old, "missing parent"))?
            .join(format!(".vwt-quarantine-{id}"));
        let oid = repo.git_checked(&old, &["rev-parse", "HEAD"])?;
        Move {
            old,
            new,
            admin,
            slot,
            oid,
            cross,
            stage: parent.join(format!(".vwt-stage-{id}")),
            trash,
            id,
            manifest: String::new(),
            phase: "planned".into(),
        }
    };
    let reloc_id =
        crate::ops_journal::writers::relocate_journal_id(&m.stage, &m.trash, &m.new, &m.id)?;
    if dry_run {
        return serde_json::to_value(&m).map_err(|e| refused(&p, e.to_string()));
    }
    if m.phase == "planned" {
        healthy(repo, &m, &m.old)?;
        require(&[(&m.old, &m.admin)], wait)?;
        if !absent(&m.new)? {
            return Err(refused(&m.new, "destination already exists"));
        }
        if m.cross {
            m.manifest = verify::digest(&m.old, false)?;
            phase(&p, &mut m, "copy")?;
        } else {
            phase(&p, &mut m, "move")?;
        }
    }
    if m.phase == "move" {
        if !absent(&m.old)? {
            healthy(repo, &m, &m.old)?;
            require(&[(&m.old, &m.admin)], wait)?;
            if !absent(&m.new)? {
                return Err(refused(&m.new, "destination occupied"));
            }
            repo.git_checked(
                &repo.git_common_dir,
                &["worktree", "move", "--", text(&m.old)?, text(&m.new)?],
            )?;
        }
        healthy(repo, &m, &m.new)?;
        phase(&p, &mut m, "register")?;
    }
    if m.phase == "copy" {
        healthy(repo, &m, &m.old)?;
        require(&[(&m.old, &m.admin)], wait)?;
        verify::matches(&m.old, &m.manifest, false)?;
        if absent(&m.stage)? {
            link_tree_with(
                &m.old,
                &m.stage,
                LinkOptions::with_link_mode(LinkMode::Copy),
                &CapabilityCache::new(),
                &TreeRun {
                    progress,
                    ..TreeRun::default()
                },
            )
            .map_err(|e| refused(&m.stage, format!("copy failed: {e}; source retained")))?;
        }
        boundary("copied", &m)?;
        verify::matches(&m.stage, &m.manifest, true)?;
        verify::matches(&m.old, &m.manifest, false)?;
        phase(&p, &mut m, "publish")?;
    }
    if m.phase == "publish" {
        require(&[(&m.old, &m.admin)], wait)?;
        verify::matches(&m.old, &m.manifest, false)?;
        if !absent(&m.stage)? {
            verify::matches(&m.stage, &m.manifest, false)?;
            publish(&m.stage, &m.new)?;
            journal::sync_dir(&parent)?;
        }
        verify::matches(&m.new, &m.manifest, false)?;
        phase(&p, &mut m, "repair")?;
    }
    if m.phase == "repair" {
        require(&[(&m.old, &m.admin), (&m.new, &m.admin)], wait)?;
        verify::matches(&m.old, &m.manifest, false)?;
        if verify_ownership_backlink(repo, &m.new).is_err() {
            verify::matches(&m.new, &m.manifest, false)?;
            boundary("repair", &m)?;
            repo.git_checked(
                &repo.git_common_dir,
                &["worktree", "repair", "--", text(&m.new)?],
            )?;
        }
        healthy(repo, &m, &m.new)?;
        phase(&p, &mut m, "register")?;
    }
    if m.phase == "register" {
        healthy(repo, &m, &m.new)?;
        slots(repo, &m)?;
        let next = if m.cross { "quarantine" } else { "done" };
        if next == "done" {
            crate::ops_journal::writers::record_relocate_journal(
                common, &reloc_id, &m.old, &m.new,
            )?;
            boundary("before-done", &m)?;
        }
        phase(&p, &mut m, next)?;
    }
    if m.phase == "quarantine" {
        healthy(repo, &m, &m.new)?;
        if !absent(&m.old)? {
            require(&[(&m.old, &m.admin), (&m.new, &m.admin)], wait)?;
            verify::matches(&m.old, &m.manifest, false)?;
            publish(&m.old, &m.trash)?;
            journal::sync_dir(
                m.trash
                    .parent()
                    .ok_or_else(|| refused(&m.trash, "missing parent"))?,
            )?;
        }
        verify::matches(&m.trash, &m.manifest, false)?;
        crate::ops_journal::writers::record_relocate_journal(common, &reloc_id, &m.old, &m.new)?;
        boundary("before-done", &m)?;
        phase(&p, &mut m, "done")?;
    }
    let env = crate::WtEnv::from_process();
    crate::local_history::hooks::rebind_worktree_path(common, &env, &m.old, &m.new);
    let mut report = serde_json::to_value(&m).map_err(|e| refused(&p, e.to_string()))?;
    report["ide_path_warnings"] = serde_json::json!(warnings(&m));
    Ok(report)
}
fn warnings(m: &Move) -> Vec<PathBuf> {
    use io::Read;
    let mut out = vec![];
    for rel in [
        ".idea/workspace.xml",
        ".idea/modules.xml",
        ".vscode/settings.json",
        ".vscode/launch.json",
    ] {
        let p = m.new.join(rel);
        if p.canonicalize().is_ok_and(|v| v.starts_with(&m.new))
            && fs::symlink_metadata(&p).is_ok_and(|v| v.is_file() && v.len() <= 256 * 1024)
        {
            let mut s = String::new();
            if fs::File::open(&p)
                .and_then(|f| f.take(256 * 1024).read_to_string(&mut s))
                .is_ok()
                && s.contains(m.old.to_string_lossy().as_ref())
            {
                out.push(p);
            }
        }
    }
    out
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(
    unsafe_code,
    reason = "exclusive rename refuses destination replacement, including an empty directory racing publication"
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "The platform no-replace rename API publishes only into a vacant destination."
)]
pub(crate) fn publish(from: &Path, to: &Path) -> WtResult<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let path =
        |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|e| refused(p, e.to_string()));
    let a = path(from)?;
    let b = path(to)?;
    // SAFETY: both paths are live C strings. No replace semantics on either OS.
    #[cfg(target_os = "linux")]
    let rc = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        ) as libc::c_int
    };
    #[cfg(target_os = "macos")]
    let rc = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_EXCL) };
    if rc != 0 {
        Err(WtError::io(to, io::Error::last_os_error()))
    } else {
        Ok(())
    }
}
#[cfg(windows)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "The platform no-replace rename API publishes only into a vacant destination."
)]
pub(crate) fn publish(from: &Path, to: &Path) -> WtResult<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    #[allow(unsafe_code, reason = "Win32 no-replace rename")]
    unsafe extern "system" {
        fn MoveFileW(a: *const u16, b: *const u16) -> i32;
    }
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    #[allow(unsafe_code, reason = "both nul-terminated buffers live for the call")]
    let rc = unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) };
    if rc == 0 {
        Err(WtError::io(to, io::Error::last_os_error()))
    } else {
        Ok(())
    }
}
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "The platform no-replace rename API publishes only into a vacant destination."
)]
pub(crate) fn publish(_: &Path, to: &Path) -> WtResult<()> {
    Err(refused(to, "no atomic no-replace rename on this platform"))
}

#[cfg(test)]
#[test]
fn lease_guard_and_zero_write_preview_with_injected_probe() {
    use std::fs;
    let (t, repo, linked) = crate::ops_journal::writers::linked_fixture();
    let common = &repo.git_common_dir;
    let vwt = common.join("vwt");
    let dest = t.path().join("dest");
    let run = |dry| {
        transaction(
            &repo,
            &linked,
            &dest,
            Ownership::AttestedRelease,
            dry,
            Duration::ZERO,
            None,
            |_, _| Ok(()),
            |_, _| Ok(()),
        )
    };
    assert!(!vwt.exists());
    run(true).unwrap();
    assert!(!vwt.exists());
    assert!(!dest.exists());
    let lease = crate::lease::acquire_agent_lease(common, &linked, None, "agent").unwrap();
    for dry in [true, false] {
        assert!(matches!(run(dry), Err(WtError::WorktreeLeased { .. })));
        assert!(!dest.exists());
    }
    let record = fs::read_dir(vwt.join("leases"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|x| x == "json"))
        .unwrap();
    let bytes = fs::read(&record).unwrap();
    drop(lease);
    fs::write(&record, bytes).unwrap();
    run(false).unwrap();
    assert!(!record.exists());
    assert!(!linked.exists() && dest.is_dir());
}

#[cfg(test)]
mod tests;

/// ```
/// let _ = vibe_wt::ops_relocate::relocate_with_before_done;
/// ```
#[doc(hidden)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn relocate_with_before_done(
    repo: &RepoContext,
    source: &Path,
    to: &Path,
    owner: Ownership,
    dry_run: bool,
    wait: Duration,
    progress: Option<&dyn ProgressSink>,
    hook: fn() -> WtResult<()>,
) -> WtResult<serde_json::Value> {
    transaction(
        repo,
        source,
        to,
        owner,
        dry_run,
        wait,
        progress,
        |ends, w| require(ends, w, repo.lock_scope),
        |phase, _| {
            if phase == "before-done" {
                hook()
            } else {
                Ok(())
            }
        },
    )
}
