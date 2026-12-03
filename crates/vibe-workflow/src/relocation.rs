//! A move publishes a complete root; only the ignored locator makes it writable.
use super::*;
use crate::model::ControlLevel;
use io::{durable, read, switch};
use publish::Approval;
use vibe_safefs::paths_overlap;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE");
const MOVE: &str = "move.json";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveIntent {
    source: Locator,
    source_generation: u64,
    source_commit: String,
    target: Locator,
    parent: String,
    stage: String,
    stage_parent: String,
    ownership: String,
    commit: Commit,
    files: BTreeMap<String, String>,
    approval: Option<Approval>,
}
fn require_path(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(UnsafePath.into()) }
}
impl Store<'_> {
    /// Relocate the selected generation without consuming its outstanding step. A publishable
    /// destination returns a STORE-3 preview; deliver its signed decision via `decide_pending`.
    /// ```
    /// use vibe_workflow::state::{MutationRequest, Store};
    /// fn relocate(store: &Store, request: &MutationRequest, generation: u64) {
    ///     let result = store.move_session(request, generation);
    /// }
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
    pub fn move_session(&self, req: &MutationRequest, observed: u64) -> Result<Value> {
        check(matches!(req.op, Operation::Move { .. }))?;
        self.transact(req, observed, None, |_| Err(InvalidState.into()))
    }
    pub(super) fn move_replay(
        &self,
        local: &str,
        s: Option<&Selected>,
        hash: &str,
    ) -> Result<Option<Value>> {
        let path = format!("{local}/{MOVE}");
        let Some(bytes) = safe(self.project.read_file_bounded(&path, 4 * CAP))? else {
            return Ok(None);
        };
        let j: MoveIntent = decode(&bytes)?;
        let Some(s) = s else { return Ok(None) };
        let matches = s.locator == j.target && canonical(&s.commit)? == canonical(&j.commit)?;
        Ok((matches && j.approval.is_some_and(|a| a.replay(hash)))
            .then(|| s.commit.last_response.clone()))
    }
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
    pub(super) fn relocate(
        &self,
        req: &MutationRequest,
        s: Selected,
        local: &str,
        mut approval: Option<Approval>,
        staged: Option<Bundle>,
    ) -> Result<Value> {
        let Operation::Move {
            storage,
            destination_id,
        } = &req.op
        else {
            return Err(InvalidState.into());
        };
        let id = &req.session_id;
        let n = s.commit.generation;
        if req.issued_generation != Some(n)
            || req.expected_predecessor.as_ref() != Some(&s.workflow.step_id)
        {
            return Err(StalePredecessor.into());
        }
        let (p, path) = self.placement(*storage, destination_id, id)?;
        let (src, old) = self.placement(s.locator.storage, &s.locator.destination_id, id)?;
        let dest = p.root_path().join(&path);
        require_path(
            !paths_overlap(&src.root_path().join(&old), &dest)
                && !paths_overlap(
                    &self.project.root_path().join(".vibe/workflow-local"),
                    &dest,
                ),
        )?;
        let base = safe(p.root_dir())?;
        let generation = n.checked_add(1).ok_or(InvalidState)?;
        let commit = Commit {
            schema: 1,
            generation,
            last_request_sha256: sha256(&req.canonical_bytes()?),
            last_response: serde_json::json!({"session_id":id,"generation":generation,"history_erased":false}),
        };
        let mut b = s.bundle.clone();
        b.insert(COMMIT.into(), canonical(&commit)?);
        let gate = |b| {
            preflight(
                self.project,
                &base,
                &path,
                *storage,
                self.grant.map(|(_, g)| g),
                b,
            )
        };
        let initial = gate(b.clone())?;
        let public = initial.is_publishable();
        let (parent, name) = initial.install(|mut parent, missing, _| {
            let (name, dirs) = missing.split_last().ok_or(UnsafePath)?;
            for d in dirs {
                let child = safe(parent.ensure_child(d))?;
                sync(&parent)?;
                parent = child;
            }
            Ok((parent, name.to_string()))
        })?;
        if let Some(b1) = staged {
            b = b1;
        } else if public {
            let preview = self.stage_preview(req, *storage, destination_id, &b, Some(&s), local)?;
            if s.workflow.control_level != ControlLevel::Yolo {
                return preview.view(self, parse(serde_json::to_value(&s.workflow))?);
            }
            let (sealed, a) = self.consume(&preview, req, None, local, Some(&s))?;
            b = sealed;
            approval = Some(a);
        }
        let checked = gate(b)?;
        require_path(checked.is_publishable() == public)?;
        let authorize = |a: Option<&Approval>, b: &Bundle, c: &Commit| -> Result<()> {
            if public != a.is_some() {
                return Err(ApprovalRequired.into());
            }
            if let Some(a) = a {
                a.check_source(Some(&s))?;
                a.check_target(destination_id, p, &parent, &[&name])?;
                a.verify(self, b, c)?;
            }
            Ok(())
        };
        authorize(approval.as_ref(), checked.bundle(), &commit)?;
        let ctl = safe(
            self.project
                .dir(&local.split('/').collect::<Vec<_>>(), false),
        )?;
        let old_parts: Vec<_> = old.split('/').collect();
        let (old_name, parts) = old_parts.split_last().ok_or(UnsafePath)?;
        let old_parent = safe(src.dir(parts, false))?;
        let source_root = safe(old_parent.open_child(old_name))?;
        require_path(identity(&source_root)? == s.locator.root_identity)?;
        let old_state = safe(old_parent.inspect_child_state(old_name))?.ok_or(UnsafePath)?;
        let stage = stage_name()?;
        // Already durable in the selected source commit before exclusive creation.
        let token = s.commit.last_request_sha256.clone();
        // If possible keep staging and retired roots in the ignored control directory. Otherwise
        // use the destination filesystem, with a separate exposure check for private bytes.
        let local_stage = safe(ctl.same_filesystem(&parent))?;
        let stage_parent = if local_stage { &ctl } else { &parent };
        if local_stage {
            self.private_stage(local, &stage, generation, checked.bundle())?;
        } else {
            let stage_check = preflight(
                self.project,
                stage_parent,
                &stage,
                *storage,
                self.grant.map(|(_, g)| g),
                checked.bundle().clone(),
            )?;
            require_path(stage_check.is_publishable() == public)?;
        }
        #[cfg(windows)]
        let owned = safe(stage_parent.create_owned_child_exclusive(&stage, &token))?;
        #[cfg(windows)]
        let root = safe(owned.directory())?;
        #[cfg(not(windows))]
        let root = safe(stage_parent.create_child_exclusive(&stage))?;
        sync(stage_parent)?;
        for (k, v) in checked.bundle() {
            let path = if k == COMMIT {
                k.clone()
            } else {
                format!("generations/{generation}/{k}")
            };
            write(p, &root, &path, v, None)?;
        }
        let j = MoveIntent {
            source: s.locator.clone(),
            source_generation: n,
            source_commit: sha256(&canonical(&s.commit)?),
            target: Locator {
                schema: 1,
                storage: *storage,
                destination_id: destination_id.clone(),
                root_identity: identity(&root)?,
            },
            parent: identity(&parent)?,
            stage_parent: identity(stage_parent)?,
            stage,
            ownership: token,
            commit,
            files: checked
                .bundle()
                .iter()
                .map(|(k, v)| (k.clone(), sha256(v)))
                .collect(),
            approval,
        };
        let bytes = canonical(&j)?;
        check(bytes.len() <= 4 * CAP)?;
        write(self.project, &ctl, MOVE, &bytes, None)?;
        let journal = Some((self.project, &ctl, MOVE, bytes.as_slice()));
        let source_current = || -> Result<()> {
            let now = self.selected(id, local)?.ok_or(SessionNotFound)?;
            check(
                now.locator == s.locator
                    && now.bundle == s.bundle
                    && canonical(&now.commit)? == canonical(&s.commit)?,
            )
        };
        (self.checkpoint)("move-before-install");
        checked.install(|target, missing, bundle| {
            require_path(identity(&target)? == j.parent && missing == [name.as_str()])?;
            source_current()?;
            authorize(j.approval.as_ref(), bundle, &j.commit)?;
            verify_tree(p, &root, &j, bundle)?;
            #[cfg(windows)]
            let published = {
                let manifest = safe(owned.manifest())?;
                let identity = owned.identity().clone();
                let lease = safe(owned.lease_existing_entries())?;
                drop(root);
                let published = safe(owned.publish_noreplace_to(
                    &target,
                    &name,
                    &j.ownership,
                    &manifest,
                    lease,
                ))?;
                durable(published.source_parent, journal)?;
                durable(published.destination_parent, journal)?;
                (published, identity, manifest)
            };
            #[cfg(not(windows))]
            {
                let state = safe(stage_parent.inspect_child_state(&j.stage))?.ok_or(UnsafePath)?;
                require_path(
                    identity(&safe(stage_parent.open_child(&j.stage))?)? == j.target.root_identity,
                )?;
                retire(stage_parent, &target, &j.stage, &name, &state, journal)?;
            }
            (self.checkpoint)("move-installed");
            let installed = safe(target.open_child(&name))?;
            let final_gate = gate(bundle.clone())?;
            require_path(final_gate.is_publishable() == public)?;
            final_gate.install(|observed, missing, bundle| {
                require_path(missing.is_empty() && identity(&observed)? == j.target.root_identity)?;
                source_current()?;
                authorize(j.approval.as_ref(), bundle, &j.commit)?;
                verify_tree(p, &installed, &j, bundle)?;
                #[cfg(windows)]
                require_path(matches!(
                    safe(published.0.reobserve_published(&published.1, &published.2))?,
                    vibe_safefs::OwnedTreeObservation::MatchesAtObservation(_)
                ))?;
                switch(self.project, &ctl, LOC, &canonical(&j.target)?, journal)
            })
        })?;
        (self.checkpoint)("move-selected");
        // Quarantine rather than recursively unlink: previous generations and any unrelated
        // descendants are never erased. Never quarantine a rebound root or expose private bytes.
        let retired = format!("retired-{}", j.ownership);
        if old_parent.same_filesystem(&ctl).unwrap_or(false)
            && self
                .private_paths(&[&format!("{local}/{retired}/")])
                .is_ok()
            && identity(&source_root).ok().as_ref() == Some(&j.source.root_identity)
        {
            drop(source_root);
            // Cutover is committed; incomplete retirement remains journaled for recovery.
            let _retirement = retire(&old_parent, &ctl, old_name, &retired, &old_state, journal);
        }
        Ok(j.commit.last_response)
    }
    fn private_stage(&self, local: &str, name: &str, generation: u64, b: &Bundle) -> Result<()> {
        let prefix = format!("{local}/{name}");
        let mut paths = vec![format!("{prefix}/"), format!("{prefix}/{COMMIT}")];
        paths.extend(
            b.keys()
                .filter(|k| k.as_str() != COMMIT)
                .map(|k| format!("{prefix}/generations/{generation}/{k}")),
        );
        self.private_paths(&paths.iter().map(String::as_str).collect::<Vec<_>>())
    }
}
fn retire(
    from: &Pinned,
    to: &Pinned,
    name: &str,
    new: &str,
    state: &vibe_safefs::EntryState,
    j: io::Journal,
) -> Result<()> {
    #[cfg(target_os = "linux")]
    safe(from.retire_directory_noreplace_to(to, name, new, state))?;
    #[cfg(not(target_os = "linux"))]
    durable(
        safe(from.rename_child_noreplace_to_durable(to, name, new, state))?,
        j,
    )?;
    durable(from.sync_directory(), j)?;
    durable(to.sync_directory(), j)
}
fn verify_tree(p: &Project, root: &Pinned, j: &MoveIntent, b: &Bundle) -> Result<()> {
    require_path(identity(root)? == j.target.root_identity)?;
    check(
        safe(p.child_names_bounded(root, 2))?.len() == 2
            && b.get(COMMIT) == Some(&read(p, root, COMMIT, CAP)?),
    )?;
    let gens = safe(root.open_child("generations"))?;
    let n = j.commit.generation.to_string();
    check(safe(p.child_names_bounded(&gens, 1))? == [n.as_str()])?;
    let payload = load_tree(p, &safe(gens.open_child(&n))?)?;
    check(payload.len() + 1 == b.len() && payload.iter().all(|(k, v)| b.get(k) == Some(v)))
}
