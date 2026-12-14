specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::{
    ledger::Record,
    restore::{Plan, Snapshot, absent, parents, preflight_with_rewind, select, sha256_hex},
    *,
};
use crate::{
    git::RepoContext,
    ops_relocate::publish,
    ops_remove::gates::verify_ownership_backlink,
    slots::{ExactSlotReservation, SlotAllocator},
};
use TrashRestoreFailpoint as F;
use std::{collections::BTreeMap, io::Write};
type Id = (u64, u64);
type Temp = (Id, (u64, u64, u64));
type Link = (PathBuf, Result<(Id, PathBuf), String>);
#[derive(Default)]
struct Undo {
    created_branch_tip: Option<(String, String)>,
    rewound_existing_branch: Option<(String, String, String)>,
    rewound_tree_pair: Option<(String, String)>,
    replace_admin_after_inverse_sync: bool,
    removed_placeholder: bool,
    owned_admin: Option<(PathBuf, Id)>,
    owned_temp_dir: Option<Temp>,
    written_payload_git: Option<WrittenFileToken>,
    published: bool,
    written_source_env: Option<WrittenFileToken>,
    created_symlinks: Vec<Link>,
}
fn admins(common: &Path) -> WtResult<BTreeMap<PathBuf, Id>> {
    let root = common.join("worktrees");
    let mut map = BTreeMap::new();
    if !absent(&root) {
        ledger::dir_identity(&root)?;
        for entry in fs::read_dir(&root).map_err(|e| WtError::io(&root, e))? {
            let p = entry.map_err(|e| WtError::io(&root, e))?.path();
            map.insert(p.clone(), ledger::dir_identity(&p)?);
        }
    }
    Ok(map)
}
fn verify(p: &Path, id: Id) -> WtResult<()> {
    if ledger::dir_identity(p)? != id {
        return Err(refused(p, "directory replaced"));
    }
    Ok(())
}
fn tear_down(src: &Path, (dir, file): Temp) -> WtResult<()> {
    verify(src, dir)?;
    let p = src.join(".git");
    if file_identity_nofollow(&p)? != file {
        return Err(refused(&p, "temporary gitfile replaced"));
    }
    fs::remove_file(&p).map_err(|e| WtError::io(&p, e))?;
    fs::remove_dir(src).map_err(|e| WtError::io(src, e))
}
fn capture(p: &Path) -> WtResult<(Id, PathBuf)> {
    let m = fs::symlink_metadata(p).map_err(|e| WtError::io(p, e))?;
    if !m.is_symlink() {
        return Err(refused(p, "expected symlink"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((
            (m.dev(), m.ino()),
            fs::read_link(p).map_err(|e| WtError::io(p, e))?,
        ))
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(p)
            .map_err(|e| WtError::io(p, e))?;
        let (dev, ino, _) = ledger::windows_handle(&f, p, None)?;
        Ok(((dev, ino), fs::read_link(p).map_err(|e| WtError::io(p, e))?))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(refused(p, "link identity unsupported"))
    }
}
fn volumes(common: &Path, r: &Record) -> WtResult<BTreeMap<u64, PathBuf>> {
    parents(&r.source)?;
    let payload = validate_staged_payload(common, r)?;
    let mut map = BTreeMap::new();
    for p in [
        common,
        &payload,
        r.source
            .parent()
            .ok_or_else(|| refused(&r.source, "missing parent"))?,
    ] {
        let id = vibe_reflink::volume_id(p).map_err(|e| refused(p, e.to_string()))?;
        map.insert(id.raw(), p.to_owned());
    }
    Ok(map)
}
fn flip(p: &Path) -> WtResult<()> {
    let mut f = open_regular_nofollow(p, true, None)?;
    use io::{Read, Seek};
    let mut byte = [0];
    f.read_exact(&mut byte)
        .and_then(|_| f.rewind())
        .and_then(|_| f.write_all(&[byte[0] ^ 1]))
        .map_err(|e| WtError::io(p, e))
}
pub(super) fn same(a: &Record, b: &Record) -> bool {
    matches!((serde_json::to_vec(a),serde_json::to_vec(b)),(Ok(x),Ok(y)) if x==y)
}

pub(super) fn execute(
    repo: &RepoContext,
    alloc: &SlotAllocator,
    r: &Record,
    fp: F,
) -> WtResult<usize> {
    let common = &repo.git_common_dir;
    let src = &r.source;
    parents(src)?;
    let _target_lease =
        crate::lease::acquire_mutation_lease_guard(common, src, "wait for worktree release")?;
    let _repo_mutation_lease = journal::lease(common)?;
    execute_with_held_leases(repo, alloc, r, None, None, fp).map_err(|(e, _)| e)
}
pub(super) fn execute_with_held_leases(
    repo: &RepoContext,
    alloc: &SlotAllocator,
    r: &Record,
    rewind: Option<&str>,
    expected: Option<Option<&str>>,
    fp: F,
) -> Result<usize, (WtError, bool)> {
    let mut completed = true;
    execute_inner(repo, alloc, r, rewind, expected, fp, &mut completed).map_err(|e| (e, completed))
}
fn execute_inner(
    repo: &RepoContext,
    alloc: &SlotAllocator,
    r: &Record,
    rewind: Option<&str>,
    expected: Option<Option<&str>>,
    fp: F,
    completed: &mut bool,
) -> WtResult<usize> {
    let common = &repo.git_common_dir;
    let src = &r.source;
    let _trash_lock = acquire_trash_lock(&trash_lock_path(common), true)?
        .ok_or_else(|| refused(common, "trash locked"))?;
    let reps = volumes(common, r)?;
    let mut guards = Vec::new();
    for rep in reps.values() {
        guards.push(volume::acquire(rep, true)?.ok_or_else(|| refused(rep, "volume locked"))?)
    }
    let current = select(common, Some(&r.id))?;
    if !same(r, &current) || reps != volumes(common, &current)? {
        return Err(refused(src, "ledger changed"));
    }
    let plan = preflight_with_rewind(repo, r, rewind)?;
    if let Some(expected) = expected
        && plan.old_git.as_ref().map(|(b, _)| sha256_hex(b)).as_deref() != expected
    {
        return Err(refused(src, "staged .git changed before locked restore"));
    }
    let payload = &plan.payload;
    let head = &plan.head;
    let default_branch = repo.default_branch_with_offline(true)?.branch;
    let slot_res = r
        .slot
        .map(|s| {
            alloc.reserve_exact_slot(
                repo,
                src,
                r.branch.as_deref().unwrap_or("detached"),
                s,
                true,
            )
        })
        .transpose()?;
    *completed = false;
    let mut undo = Undo::default();
    let fault = || refused(src, format!("simulated {fp:?}"));
    let precommit_res: WtResult<usize> = (|| {
        if plan.create
            && let Some(b) = &r.branch
        {
            repo.git_checked(
                common,
                &[
                    "update-ref",
                    "--no-deref",
                    &format!("refs/heads/{b}"),
                    head,
                    "",
                ],
            )?;
            undo.created_branch_tip = Some((b.clone(), head.clone()))
        }
        if let Some(id) = plan.placeholder {
            verify(src, id)?;
            fs::remove_dir(src).map_err(|e| WtError::io(src, e))?;
            undo.removed_placeholder = true
        }
        let before = admins(common)?;
        let git = src.join(".git");
        if fp == F::InjectPreAddForeignGitDir {
            fs::create_dir(src).map_err(|e| WtError::io(src, e))?;
            fs::write(&git, b"FOREIGN_SENTINEL").map_err(|e| WtError::io(&git, e))?;
        }
        let path = src
            .to_str()
            .ok_or_else(|| refused(src, "non-UTF-8 destination worktree path"))?;
        let args: &[&str] = match &r.branch {
            Some(b) => &["worktree", "add", "--no-checkout", "--", path, b],
            None => &[
                "worktree",
                "add",
                "--no-checkout",
                "--detach",
                "--",
                path,
                head,
            ],
        };
        let add = repo.git(common, args)?;
        let new: Vec<_> = admins(common)?
            .into_iter()
            .filter(|(p, _)| !before.contains_key(p))
            .collect();
        if !add.success {
            return Err(refused(
                src,
                if new.is_empty() {
                    "worktree add failed"
                } else {
                    "uncertain partial worktree admin leftover"
                },
            ));
        }
        let [admin] = new.as_slice() else {
            return Err(refused(src, "cannot prove new worktree admin"));
        };
        if fp == F::SimulateMissingAdminProofAfterAdd {
            publish(&admin.0, &common.join("hidden-admin"))?;
        }
        let back = verify_ownership_backlink(repo, src)?;
        if admin.0 != back.wt_admin_dir {
            return Err(refused(src, "admin mismatch"));
        }
        verify(&admin.0, admin.1)?;
        let reg = ledger::dir_identity(src)?;
        let file = file_identity_nofollow(&git)?;
        undo.owned_admin = Some(admin.clone());
        undo.owned_temp_dir = Some((reg, file));
        let fresh = read_verified_regular_nofollow(&git, file)?;
        if fp == F::ReplaceAdminBeforeRollback {
            publish(&admin.0, &common.join("hidden-admin"))?;
            fs::create_dir(&admin.0).map_err(|e| WtError::io(&admin.0, e))?;
            let p = admin.0.join("sentinel.txt");
            fs::write(&p, b"foreign").map_err(|e| WtError::io(&p, e))?;
            return Err(fault());
        }
        if fp == F::AfterGitRegister {
            return Err(fault());
        }
        write_tracked_regular_file(
            payload,
            r.identity,
            &payload.join(".git"),
            plan.old_git.as_ref().map(|(b, id)| (*id, b.as_slice())),
            &fresh,
            true,
            &mut undo.written_payload_git,
            || {},
            false,
        )?;
        tear_down(
            src,
            undo.owned_temp_dir
                .ok_or_else(|| refused(src, "missing registration proof"))?,
        )?;
        undo.owned_temp_dir = None;
        if fp == F::InjectOccupiedDestBeforePublish {
            fs::create_dir(src).map_err(|e| WtError::io(src, e))?;
        }
        verify(payload, r.identity)?;
        publish(payload, src)?;
        undo.published = true;
        verify(src, r.identity)?;
        repo.git_checked(src, &["read-tree", head])?;
        let _ = repo.git(src, &["update-index", "--refresh", "-q"]);
        if repo.git_checked(src, &["rev-parse", "HEAD"])? != *head
            || match &r.branch {
                Some(b) => {
                    repo.git_checked(src, &["symbolic-ref", "-q", "HEAD"])?
                        != format!("refs/heads/{b}")
                }
                None => repo.git(src, &["symbolic-ref", "-q", "HEAD"])?.success,
            }
        {
            return Err(refused(src, "unexpected restored HEAD"));
        }
        if let Some(to) = rewind.filter(|to| *to != head) {
            crate::ops_undo::sync_tree(repo, src, head, to)?;
            undo.rewound_tree_pair = Some((head.clone(), to.into()));
            if let Some(b) = &r.branch {
                repo.git_checked(
                    common,
                    &[
                        "update-ref",
                        "--no-deref",
                        &format!("refs/heads/{b}"),
                        to,
                        head,
                    ],
                )?;
                if plan.create {
                    undo.created_branch_tip = Some((b.clone(), to.into()))
                } else {
                    undo.rewound_existing_branch = Some((b.clone(), head.clone(), to.into()))
                }
            }
        }
        if fp == F::ReplaceAdminAfterPublishBeforeRollback {
            undo.replace_admin_after_inverse_sync = true;
            return Err(fault());
        }
        if let Some(res) = &slot_res {
            let env = src.join(".env.vwt");
            if fp == F::InjectLateEnvCreationBeforeEnvWrite {
                File::create_new(&env)
                    .and_then(|mut f| f.write_all(b"LATE_USER_ENV=1\n"))
                    .map_err(|e| WtError::io(&env, e))?;
            }
            let mut edit = Ok(());
            crate::slots::exact::write_restored_env_file_from_snapshot(
                src,
                r.identity,
                plan.old_env.as_ref(),
                &alloc.env_vars_for(res.record(), &default_branch),
                &mut undo.written_source_env,
                || {
                    if fp == F::EditSourceEnvAfterTempSyncBeforePersist {
                        edit = flip(&env)
                    }
                },
                fp == F::AfterEnvPersistBeforeSync,
            )?;
            edit?;
            if fp == F::ReplaceSourceEnvWithForeignRegularBeforeRollback {
                let mut tmp =
                    tempfile::NamedTempFile::new_in(src).map_err(|e| WtError::io(src, e))?;
                tmp.write_all(b"FOREIGN_REGULAR_ENV=1\n")
                    .map_err(|e| WtError::io(&env, e))?;
                tmp.persist(&env).map_err(|e| WtError::io(&env, e.error))?;
                return Err(fault());
            }
            if fp == F::EditSourceEnvSameLengthInPlaceBeforeRollback {
                flip(&env)?;
                return Err(fault());
            }
        }
        for link in &r.evicted_symlinks {
            let dest = src.join(&link.rel_path);
            verify(src, r.identity)?;
            parents(&dest)?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(&link.target, &dest).map_err(|e| WtError::io(&dest, e))?;
            #[cfg(windows)]
            {
                use std::os::windows::fs::{symlink_dir, symlink_file};
                let target = Path::new(&link.target);
                let parent = dest
                    .parent()
                    .ok_or_else(|| refused(&dest, "missing link parent"))?;
                if parent.join(target).is_dir() {
                    symlink_dir(target, &dest)
                } else {
                    symlink_file(target, &dest)
                }
                .map_err(|e| WtError::io(&dest, e))?;
            }
            #[cfg(not(any(unix, windows)))]
            return Err(refused(&dest, "symlink replay unsupported"));
            undo.created_symlinks
                .push((dest.clone(), capture(&dest).map_err(|e| e.to_string())));
            if undo
                .created_symlinks
                .last()
                .is_some_and(|(_, v)| v.is_err())
            {
                return Err(refused(&dest, "cannot prove created link"));
            }
        }
        if fp == F::AfterPublishBeforeCommit {
            return Err(fault());
        }
        Ok(undo.created_symlinks.len())
    })();
    let count = match precommit_res {
        Ok(n) => n,
        Err(e) => return rollback_precommit(repo, r, &plan, undo, slot_res, e, completed),
    };
    // Only a confirmed old ledger permits compensation past this point.
    let p = ledger::record_path(common, &r.id);
    let mut next = r.clone();
    next.phase = "restored".into();
    let saved = if fp == F::BeforeLedgerPersist {
        Err(fault())
    } else {
        ledger::save_bounded_record(&p, &mut next).and_then(|_| {
            if matches!(
                fp,
                F::AfterLedgerPersistSyncError | F::IndeterminateLedgerReloadAfterSaveError
            ) {
                Err(fault())
            } else {
                Ok(())
            }
        })
    };
    if let Err(e) = saved {
        let reload = if fp == F::IndeterminateLedgerReloadAfterSaveError {
            Err(fault())
        } else {
            ledger::load(&p)
        };
        match reload {
            Ok(row) if same(&row, r) => {
                return rollback_precommit(repo, r, &plan, undo, slot_res, e, completed);
            }
            Ok(row) if same(&row, &next) => {}
            _ => {
                if let Some(res) = slot_res {
                    res.disarm_on_indeterminate()
                }
                return Err(refused(&p, format!("{e}; indeterminate ledger outcome")));
            }
        }
    }
    if let Some(res) = slot_res {
        res.commit()
    }
    Ok(count)
}

fn revert(
    root: &Path,
    id: Id,
    name: &str,
    token: WrittenFileToken,
    old: &Snapshot,
) -> WtResult<()> {
    let p = root.join(name);
    let (file, bytes) = token.map_err(|e| refused(&p, e))?;
    verify(root, id)?;
    if read_verified_regular_nofollow(&p, file)? != bytes {
        return Err(refused(&p, "edited after write"));
    }
    if let Some((original, _)) = old {
        write_tracked_regular_file(
            root,
            id,
            &p,
            Some((file, &bytes)),
            original,
            true,
            &mut None,
            || {},
            false,
        )
    } else {
        fs::remove_file(&p).map_err(|e| WtError::io(&p, e))
    }
}
fn rollback_precommit(
    repo: &RepoContext,
    r: &Record,
    plan: &Plan,
    mut undo: Undo,
    slot: Option<ExactSlotReservation>,
    orig: WtError,
    completed: &mut bool,
) -> WtResult<usize> {
    let src = &r.source;
    let payload = &plan.payload;
    let rb_steps: WtResult<()> = (|| {
        if undo.published {
            verify(src, r.identity)?
        }
        for (p, proof) in undo.created_symlinks.drain(..).rev() {
            let expected = proof.map_err(|e| refused(&p, e))?;
            verify(src, r.identity)?;
            parents(&p)?;
            if capture(&p)? != expected {
                return Err(refused(&p, "link replaced"));
            }
            nofollow::unlink_symlink_or_junction(&p)?
        }
        if let Some(token) = undo.written_source_env.take() {
            revert(src, r.identity, ".env.vwt", token, &plan.old_env)?
        }
        if undo.published {
            verify(src, r.identity)?;
            if let Some((old, new)) = undo.rewound_tree_pair.take() {
                crate::ops_undo::sync_tree(repo, src, &new, &old)?;
            }
            if undo.replace_admin_after_inverse_sync
                && let Some((admin, _)) = &undo.owned_admin
            {
                publish(admin, &repo.git_common_dir.join("hidden-admin-post-pub"))?;
                fs::create_dir(admin)
                    .and_then(|_| fs::write(admin.join("sentinel.txt"), b"foreign"))
                    .map_err(|e| WtError::io(admin, e))?;
            }
            publish(src, payload)?;
            verify(payload, r.identity)?
        }
        if let Some(token) = undo.written_payload_git.take() {
            revert(payload, r.identity, ".git", token, &plan.old_git)?
        }
        if let Some(temp) = undo.owned_temp_dir {
            tear_down(src, temp)?
        }
        if let Some((admin, id)) = undo.owned_admin {
            verify(&admin, id)?;
            remove_tree_nofollow(&admin)?;
        }
        if undo.removed_placeholder && absent(src) {
            fs::create_dir(src).map_err(|e| WtError::io(src, e))?;
        }
        if let Some((b, tip)) = undo.created_branch_tip {
            repo.git_checked(
                &repo.git_common_dir,
                &[
                    "update-ref",
                    "--no-deref",
                    "-d",
                    &format!("refs/heads/{b}"),
                    &tip,
                ],
            )?;
        }
        if let Some((b, old, new)) = undo.rewound_existing_branch {
            repo.git_checked(
                &repo.git_common_dir,
                &[
                    "update-ref",
                    "--no-deref",
                    &format!("refs/heads/{b}"),
                    &old,
                    &new,
                ],
            )?;
        }
        Ok(())
    })();
    if let Err(e) = rb_steps {
        if let Some(res) = slot {
            res.disarm_on_indeterminate()
        }
        return Err(refused(src, format!("{orig}; rollback halted: {e}")));
    }
    if let Some(res) = slot {
        res.rollback()
            .map_err(|e| refused(src, format!("{orig}; slot rollback failed: {e}")))?
    }
    *completed = true;
    Err(orig)
}
