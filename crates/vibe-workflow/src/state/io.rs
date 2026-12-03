//! Resolve local authority and publish snapshots through held directories.
use super::wire::{digest, valid_id};
use super::*;

use serde::de::DeserializeOwned;
use std::process::Command;
use vibe_safefs::{ChildKind, DirectoryDurability as Dur};
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
pub(super) fn safe<T, E>(v: std::result::Result<T, E>) -> Result<T> {
    v.map_err(|_| UnsafePath.into())
}
pub(super) fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    parse(serde_json::from_slice(bytes))
}

impl Store<'_> {
    fn check_grants(&self) -> Result<()> {
        if !self.project.original_ancestry_matches()
            || self
                .grant
                .is_some_and(|(_, p)| !p.original_ancestry_matches())
        {
            return Err(UnsafePath.into());
        }
        Ok(())
    }
    /// Observe publication boundaries (also permits deterministic interruption tests).
    pub fn with_checkpoint(mut self, f: fn(&str)) -> Self {
        self.checkpoint = f;
        self
    }
    pub(super) fn read_snapshot(
        &self,
        project: &Project,
        root: &Pinned,
        id: &str,
        locator: Locator,
    ) -> Result<Selected> {
        let bytes = read(project, root, COMMIT, CAP)?;
        let commit: Commit = decode(&bytes)?;
        check(canonical(&commit)? == bytes)?;
        check(commit.schema == 1 && commit.generation > 0 && digest(&commit.last_request_sha256))?;
        let gen_dir =
            safe(safe(root.open_child("generations"))?.open_child(&commit.generation.to_string()))?;
        let bundle = load_tree(project, &gen_dir)?;
        let w = workflow(&bundle, id)?;
        Ok(Selected {
            locator,
            commit,
            bundle,
            workflow: w,
        })
    }
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
    pub fn status(&self, session_id: &str) -> Result<Value> {
        self.check_grants()?;
        ProjectPolicy::load(self.project)?;
        let local = self.local(session_id)?;
        let s = self.selected(session_id, &local)?;
        let n = s.as_ref().map_or(0, |s| s.commit.generation);
        let mut v = s
            .as_ref()
            .map(|s| parse(serde_json::to_value(&s.workflow)))
            .transpose()?
            .unwrap_or_default();
        if let Some(p) = self.pending(&local, n)? {
            return p.view(self, v);
        }
        if s.is_none() {
            return self.import_status(session_id, &local);
        }
        if let Some(s) = &s {
            self.import_view(s, &mut v)?;
            owner::sheet(s, &mut v)?;
        }
        v["generation"] = n.into();
        Ok(v)
    }

    pub(super) fn placement(
        &self,
        kind: StorageKind,
        destination: &str,
        id: &str,
    ) -> Result<(&Project, String)> {
        self.check_grants()?;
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
        self.check_grants()?;
        if !valid_id(id) && vibe_safefs::ensure_safe_component(id).is_err() {
            return Err(UnsafePath.into());
        }
        check(valid_id(id))?;
        let path = format!(".vibe/workflow-local/{id}");
        let lock = format!(".vibe/workflow-{id}.lock");
        self.private_paths(&[
            ".vibe/workflow-local/",
            &format!("{path}/"),
            &format!("{path}/{LOC}"),
            &format!("{path}/{INTENT}"),
            &format!("{path}/pending.json"),
            &format!("{path}/move.json"),
            &lock,
        ])?;
        safe(self.project.preflight(&format!("{path}/{LOC}")))?;
        Ok(path)
    }
    pub(super) fn private_paths(&self, paths: &[&str]) -> Result<()> {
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
                if identity(&root)? != locator.root_identity {
                    return Err(UnsafePath.into());
                }
                let mut selected = self.read_snapshot(project, &root, id, locator)?;
                let Selected {
                    locator,
                    commit,
                    bundle,
                    ..
                } = &selected;
                if let Some(bytes) = safe(
                    self.project
                        .read_file_bounded(&format!("{local}/{INTENT}"), 4 * CAP),
                )? {
                    let i: Intent = decode(&bytes)?;
                    if i.commit.generation == commit.generation && i.publication.is_some() {
                        check(
                            &i.locator == locator
                                && canonical(&i.commit)? == canonical(commit)?
                                && child_id(
                                    &safe(root.open_child("generations"))?,
                                    &commit.generation.to_string(),
                                )? == i.identity
                                && bundle.len() == i.files.len()
                                && bundle
                                    .iter()
                                    .all(|(k, v)| i.files.get(k) == Some(&sha256(v))),
                        )?;
                    }
                }
                self.apply_adoption(&mut selected)?;
                Ok(Some(selected))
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
pub(super) type Journal<'a> = Option<(&'a Project, &'a Pinned, &'a str, &'a [u8])>;
pub(super) fn durable(d: Dur, j: Journal<'_>) -> Result<()> {
    match (d, j) {
        (Dur::Synced, _) => Ok(()),
        (Dur::JournalRecoverable, Some((p, ctl, name, b))) => {
            check(read(p, ctl, name, 4 * CAP)? == b)
        }
        _ => Err(InvalidState.into()),
    }
}
pub(super) fn sync(dir: &Pinned) -> Result<()> {
    durable(dir.sync_directory(), None)
}
pub(super) fn write(p: &Project, dir: &Pinned, name: &str, b: &[u8], j: Journal<'_>) -> Result<()> {
    if !p.original_ancestry_matches() {
        return Err(UnsafePath.into());
    }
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

impl Store<'_> {
    pub(super) fn finish(
        &self,
        p: &Project,
        root: &Pinned,
        ctl: &Pinned,
        i: &Intent,
        clearance: Option<&VerifiedPublication>,
        id: &str,
    ) -> Result<()> {
        check(identity(root)? == i.locator.root_identity)?;
        let gens = safe(root.open_child("generations"))?;
        let number = i.commit.generation.to_string();
        let installed = safe(gens.open_child_checked(&number))?.is_some();
        let source = if installed { &number } else { &i.stage };
        let state = safe(gens.inspect_child_state(source))?.ok_or(InvalidState)?;
        check(state.identity.as_str() == i.identity)?;
        let mut b = load_tree(p, &safe(gens.open_child(source))?)?;
        check(
            b.len() == i.files.len() && b.iter().all(|(k, v)| i.files.get(k) == Some(&sha256(v))),
        )?;
        workflow(&b, id)?;
        let bytes = canonical(&i.commit)?;
        check(bytes.len() <= CAP)?;
        b.insert(COMMIT.into(), bytes.clone());
        let checked = preflight(
            self.project,
            root,
            "",
            i.locator.storage,
            self.grant.map(|(_, g)| g),
            b,
        )?;
        if let Some(a) = &i.publication {
            check(checked.is_publishable())?;
            a.verify(self, checked.bundle(), &i.commit)?;
        } else {
            authorize(
                &checked,
                clearance,
                &i.commit,
                Some(&i.locator.root_identity),
            )?;
        }
        checked.install(|root, _, bundle| {
            let journal = canonical(i)?;
            let j = Some((self.project, ctl, INTENT, journal.as_slice()));
            if !installed {
                #[cfg(target_os = "linux")]
                safe(gens.retire_directory_noreplace_to(&gens, source, &number, &state))?;
                #[cfg(not(target_os = "linux"))]
                durable(
                    safe(gens.rename_child_noreplace_to_durable(&gens, source, &number, &state))?,
                    j,
                )?;
            }
            durable(gens.sync_directory(), j)?;
            check(child_id(&gens, &number)? == i.identity)?;
            (self.checkpoint)("installed");
            let actual = load_tree(p, &safe(gens.open_child(&number))?)?;
            check(
                actual.len() + 1 == bundle.len()
                    && actual.iter().all(|(k, v)| bundle.get(k) == Some(v)),
            )?;
            let current = safe(p.read_file_bounded_in(&root, COMMIT, CAP))?;
            if current.as_deref() != Some(&bytes) {
                check(current.as_ref().map(|v| sha256(v)) == i.old)?;
                if let Some(v) = clearance {
                    v.recheck()?;
                }
                if let Some(a) = &i.publication {
                    let local = self.local(id)?;
                    a.check_source(self.selected(id, &local)?.as_ref())?;
                    let final_write = preflight(
                        self.project,
                        &root,
                        "",
                        i.locator.storage,
                        self.grant.map(|(_, g)| g),
                        bundle.clone(),
                    )?;
                    check(final_write.is_publishable())?;
                    a.verify(self, final_write.bundle(), &i.commit)?;
                    final_write.install(|root, _, _| switch(p, &root, COMMIT, &bytes, j))?;
                } else {
                    switch(p, &root, COMMIT, &bytes, j)?;
                }
            }
            (self.checkpoint)("committed");
            let loc = canonical(&i.locator)?;
            let selected = safe(self.project.read_file_bounded_in(ctl, LOC, CAP))?;
            if selected.is_none() && i.old.is_none() {
                switch(self.project, ctl, LOC, &loc, j)?;
            } else {
                check(selected.as_ref() == Some(&loc))?;
            }
            (self.checkpoint)("selected");
            Ok(())
        })
    }
}

pub(super) struct Installation<'a> {
    pub project: &'a Project,
    pub path: &'a str,
    pub local: &'a str,
    pub old: Option<String>,
    pub selected: Option<&'a Selected>,
    pub commit: Commit,
    pub kind: StorageKind,
    pub dest: &'a str,
    pub id: &'a str,
    pub approved: Option<publish::Approval>,
    pub clearance: Option<&'a VerifiedPublication<'a>>,
}
impl Store<'_> {
    pub(super) fn install(
        &self,
        checked: crate::portable::CheckedWrite,
        ctx: Installation,
    ) -> Result<Value> {
        let Installation {
            project,
            path,
            local,
            old,
            selected: s,
            commit,
            kind,
            dest,
            id,
            approved,
            clearance,
        } = ctx;
        let n = commit.generation - 1;
        checked.install(|mut root, missing, bundle| {
            if let Some(a) = &approved {
                a.check_source(s)?;
                a.check_target(dest, project, &root, missing)?;
            }
            if n == 0 && missing.is_empty() {
                return Err(UnsafePath.into());
            }
            let bootstrap_stage = (n == 0).then(stage_name).transpose()?;
            for (ix, p) in missing.iter().enumerate() {
                let child = if let Some(name) = &bootstrap_stage
                    && ix + 1 == missing.len()
                {
                    safe(root.create_child_exclusive(name))?
                } else {
                    safe(root.ensure_child(p))?
                };
                sync(&root)?;
                root = child;
            }
            let locator = Locator {
                import: s.and_then(|s| s.locator.import.clone()),
                schema: 1,
                storage: kind,
                destination_id: dest.into(),
                root_identity: identity(&root)?,
            };
            check(s.as_ref().is_none_or(|s| s.locator == locator))?;
            let gens = safe(root.ensure_child("generations"))?;
            sync(&root)?;
            let stage = stage_name()?;
            let staged = safe(gens.create_child_exclusive(&stage))?;
            sync(&gens)?;
            let mut files = BTreeMap::new();
            for (p, bytes) in bundle.iter().filter(|(p, _)| *p != COMMIT) {
                write(project, &staged, p, bytes, None)?;
                files.insert(p.clone(), sha256(bytes));
            }
            let i = Intent {
                old,
                bootstrap_stage,
                locator,
                commit,
                identity: child_id(&gens, &stage)?,
                stage,
                files,
                publication: approved,
            };
            let journal = canonical(&i)?;
            check(journal.len() <= 4 * CAP)?;
            write(
                self.project,
                &safe(self.project.root_dir())?,
                &format!("{local}/{INTENT}"),
                &journal,
                None,
            )?;
            let ctl = safe(
                self.project
                    .dir(&local.split('/').collect::<Vec<_>>(), false),
            )?;
            let root = resume_root(project, path, &i)?;
            self.finish(project, &root, &ctl, &i, clearance, id)?;
            Ok(i.commit.last_response)
        })
    }
}
