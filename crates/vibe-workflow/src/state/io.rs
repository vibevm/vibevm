//! Resolve local authority and publish snapshots through held directories.
use super::{
    CAP, COMMIT, Commit, FILE_CAP, INTENT, Intent, LOC, Locator, Selected, Store,
    VerifiedPublication,
    wire::{Result, check, digest, parse, valid_id, workflow},
};
use crate::{error::WorkflowErrorCode::*, model::StorageKind, portable::Bundle};
use serde::de::DeserializeOwned;
use std::process::Command;
use vibe_safefs::{ChildKind, DirectoryDurability as Dur, Pinned, Project};
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
pub(super) fn safe<T, E>(v: std::result::Result<T, E>) -> Result<T> {
    v.map_err(|_| UnsafePath.into())
}
pub(super) fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    parse(serde_json::from_slice(bytes))
}

impl Store<'_> {
    pub(super) fn placement(
        &self,
        kind: StorageKind,
        destination: &str,
        id: &str,
    ) -> Result<(&Project, String)> {
        match (kind, destination) {
            (StorageKind::Private, "private") => {
                Ok((self.project, format!(".vibe/workflows/{id}")))
            }
            (StorageKind::Shared, "shared") => Ok((self.project, format!("vibevm/workflows/{id}"))),
            (StorageKind::Custom, d) => self
                .grant
                .filter(|(bound, _)| *bound == d)
                .map(|(_, g)| (g, id.into()))
                .ok_or(UnsafePath.into()),
            _ => Err(UnsafePath.into()),
        }
    }
    // Git's directory pathspec includes tracked descendants. Never write a lock,
    // locator or journal until its local namespace is known to be private.
    pub(super) fn local(&self, id: &str) -> Result<String> {
        check(valid_id(id))?;
        let path = format!(".vibe/workflow-local/{id}");
        let lock = format!(".vibe/workflow-{id}.lock");
        self.private_paths(&[
            ".vibe/workflow-local/",
            &format!("{path}/"),
            &format!("{path}/{LOC}"),
            &format!("{path}/{INTENT}"),
            &lock,
        ])?;
        safe(self.project.preflight(&format!("{path}/{LOC}")))?;
        Ok(path)
    }
    fn private_paths(&self, paths: &[&str]) -> Result<()> {
        let git = |args: &[&str]| {
            let mut cmd = Command::new("git");
            for (k, _) in std::env::vars_os() {
                if k.to_string_lossy().starts_with("GIT_") {
                    cmd.env_remove(k);
                }
            }
            safe(
                cmd.env("GIT_OPTIONAL_LOCKS", "0")
                    .current_dir(self.project.root_path())
                    .args(args)
                    .args(paths)
                    .output(),
            )
        };
        let tracked = git(&["--literal-pathspecs", "ls-files", "-z", "--"])?;
        if !tracked.status.success() || !tracked.stdout.is_empty() {
            return Err(UnsafePath.into());
        }
        let ignored = git(&["check-ignore", "--"])?;
        if !ignored.status.success()
            || ignored
                .stdout
                .split(|c| *c == b'\n')
                .filter(|s| !s.is_empty())
                .count()
                != paths.len()
        {
            return Err(UnsafePath.into());
        }
        Ok(())
    }
    pub(super) fn selected(&self, id: &str, local: &str) -> Result<Option<Selected>> {
        let path = format!("{local}/{LOC}");
        for _ in 0..3 {
            let Some(bytes) = safe(self.project.read_file_bounded(&path, CAP))? else {
                return Ok(None);
            };
            let locator: Locator = decode(&bytes)?;
            check(locator.schema == 1)?;
            let loaded = (|| {
                let (project, path) =
                    self.placement(locator.storage, &locator.destination_id, id)?;
                let root = safe(project.dir(&path.split('/').collect::<Vec<_>>(), false))?;
                check(identity(&root)? == locator.root_identity)?;
                let commit: Commit = decode(&read(project, &root, COMMIT, CAP)?)?;
                check(
                    commit.schema == 1
                        && commit.generation > 0
                        && digest(&commit.last_request_sha256),
                )?;
                let gen_dir = safe(
                    safe(root.open_child("generations"))?
                        .open_child(&commit.generation.to_string()),
                )?;
                let bundle = load_tree(project, &gen_dir)?;
                let w = workflow(&bundle, id)?;
                Ok(Some(Selected {
                    locator,
                    commit,
                    bundle,
                    workflow: w,
                }))
            })();
            if safe(self.project.read_file_bounded(&path, CAP))?.as_ref() == Some(&bytes) {
                return loaded;
            }
        }
        Err(ConcurrentAdvance.into())
    }
}
pub(super) fn stage_name() -> Result<String> {
    Ok(format!(
        "stage-{}-{}",
        std::process::id(),
        parse(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))?.as_nanos()
    ))
}
// On bootstrap the final name is never occupied until the journal identifies
// the exclusively created sibling. A crash while staging cannot squat the ID.
pub(super) fn resume_root(p: &Project, path: &str, i: &Intent) -> Result<Pinned> {
    let (parent, name) = safe(vibe_safefs::split_relative(path))?;
    let parent = safe(p.dir(
        &parent.iter().map(String::as_str).collect::<Vec<_>>(),
        false,
    ))?;
    if let Some(root) = safe(parent.open_child_checked(&name))? {
        check(identity(&root)? == i.locator.root_identity)?;
        return Ok(root);
    }
    let stage = i.bootstrap_stage.as_ref().ok_or(InvalidState)?;
    check(
        i.old.is_none()
            && stage.starts_with("stage-")
            && identity(&safe(parent.open_child(stage))?)? == i.locator.root_identity,
    )?;
    let expected = safe(parent.inspect_child_state(stage))?.ok_or(InvalidState)?;
    #[cfg(target_os = "linux")]
    safe(parent.retire_directory_noreplace_to(&parent, stage, &name, &expected))?;
    #[cfg(not(target_os = "linux"))]
    durable(
        safe(parent.rename_child_noreplace_to_durable(&parent, stage, &name, &expected))?,
        None,
    )?;
    sync(&parent)?;
    let root = safe(parent.open_child(&name))?;
    check(identity(&root)? == i.locator.root_identity)?;
    Ok(root)
}
pub(super) fn authorize(
    c: &crate::portable::CheckedWrite<'_>,
    clearance: Option<&VerifiedPublication>,
    commit: &Commit,
    root: Option<&str>,
) -> Result<()> {
    let Some(v) = clearance else {
        return if c.is_publishable() {
            Err(ApprovalRequired.into())
        } else {
            Ok(())
        };
    };
    if v.request != commit.last_request_sha256 {
        return Err(ApprovalRequired.into());
    }
    if Some(v.root.as_str()) != root || &v.inventory != c.digests() {
        return Err(StaleApproval.into());
    }
    v.recheck()
}
pub(super) fn identity(dir: &Pinned) -> Result<String> {
    let at = safe(Project::open(dir.path()))?;
    check(safe(at.root_identity())? == safe(dir.identity())?)?;
    safe(at.identity_token())
}
pub(super) fn child_id(dir: &Pinned, name: &str) -> Result<String> {
    Ok(safe(dir.inspect_child_state(name))?
        .ok_or(InvalidState)?
        .identity
        .as_str()
        .into())
}
pub(super) fn read(p: &Project, dir: &Pinned, path: &str, cap: usize) -> Result<Vec<u8>> {
    safe(p.read_file_bounded_in(dir, path, cap))?.ok_or(InvalidState.into())
}
pub(super) fn load_tree(p: &Project, dir: &Pinned) -> Result<Bundle> {
    fn walk(p: &Project, dir: &Pinned, prefix: &str, b: &mut Bundle) -> Result<()> {
        check(prefix.len() < 4096 && prefix.matches('/').count() < 32)?;
        for name in safe(p.child_names_bounded(dir, 4096))? {
            let key = format!("{prefix}{name}");
            match safe(dir.child_kind(&name))? {
                Some(ChildKind::Directory) => {
                    check(
                        key == "evidence"
                            || key.starts_with("evidence/")
                            || key == "effects"
                            || (prefix == "effects/" && digest(&name)),
                    )?;
                    walk(p, &safe(dir.open_child(&name))?, &format!("{key}/"), b)?;
                }
                Some(ChildKind::Regular) => {
                    check(b.len() < 4096)?;
                    b.insert(key, read(p, dir, &name, FILE_CAP)?);
                }
                _ => return Err(UnsafePath.into()),
            }
        }
        Ok(())
    }
    let mut b = Bundle::new();
    walk(p, dir, "", &mut b)?;
    Ok(b)
}
type Journal<'a> = Option<(&'a Project, &'a Pinned, &'a [u8])>;
pub(super) fn durable(d: Dur, j: Journal<'_>) -> Result<()> {
    match (d, j) {
        (Dur::Synced, _) => Ok(()),
        (Dur::JournalRecoverable, Some((p, ctl, b))) => check(read(p, ctl, INTENT, 4 * CAP)? == b),
        _ => Err(InvalidState.into()),
    }
}
pub(super) fn sync(dir: &Pinned) -> Result<()> {
    durable(dir.sync_directory(), None)
}
pub(super) fn write(p: &Project, dir: &Pinned, name: &str, b: &[u8], j: Journal<'_>) -> Result<()> {
    let w = parse(p.write_atomic_durable_in(dir, name, b))?;
    check(w.file_synced)?;
    for s in w.directory_syncs {
        durable(s.durability, j)?;
    }
    Ok(())
}
// Caller holds the session lock. After any potentially visible switch never
// return an ordinary refusal merely because the post-rename check failed.
pub(super) fn switch(
    p: &Project,
    dir: &Pinned,
    name: &str,
    b: &[u8],
    j: Journal<'_>,
) -> Result<()> {
    match write(p, dir, name, b, j) {
        Ok(()) => Ok(()),
        Err(e) => match p.read_file_bounded_in(dir, name, CAP) {
            Ok(Some(v)) if v == b => {
                durable(dir.sync_directory(), j).map_err(|_| ConcurrentAdvance.into())
            }
            Ok(None) => Err(e),
            _ => Err(ConcurrentAdvance.into()),
        },
    }
}
