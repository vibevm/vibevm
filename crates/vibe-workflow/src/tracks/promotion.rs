//! A signed mapping is authority for one typed projection, not permission to fold it.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
use crate::{
    decision::{ArtifactDigest, EffectAction, EffectManifest, FileEffect},
    error::WorkflowErrorCode::{self as Error, *},
    model::*,
    state::{Workflow, sha256},
    tracks::selection,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use vibe_requirements::change::{
    ChangeModel, DocumentSet, FoldEvaluation, OperationOutcome, WritablePreview,
};
use vibe_safefs::Project;

type Result<T> = std::result::Result<T, Error>;
pub(crate) const OWNER: &str = "review-import";
pub(crate) const PREFIX: &str = "import-wf-";
pub(crate) fn read(p: &Project, path: &str) -> Result<Vec<u8>> {
    p.read_source_bytes(path)
        .map_err(|_| UnsafePath)?
        .ok_or(PrerequisiteMissing)
}
pub(crate) fn blob(p: &Project, oid: &str, path: &str) -> Result<Vec<u8>> {
    let out = crate::portable::git(p.root_path())
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_NO_LAZY_FETCH", "1")
        .args([
            "--git-dir=.git",
            "cat-file",
            "blob",
            &format!("{oid}:{path}"),
        ])
        .output()
        .map_err(|_| PrerequisiteMissing)?;
    if !out.status.success() || !p.original_ancestry_matches() {
        return Err(PrerequisiteMissing);
    }
    Ok(out.stdout)
}
fn manifest(p: &Project) -> Result<vibe_core::manifest::Manifest> {
    String::from_utf8(read(p, "vibe.toml")?)
        .ok()
        .and_then(|s| vibe_core::manifest::Manifest::parse_str(&s).ok())
        .ok_or(PrerequisiteMissing)
}
fn destination(p: &Project, target: &str) -> Result<String> {
    let m = manifest(p)?;
    let node = m.consumer_node().ok_or(PrerequisiteMissing)?;
    let (doc, _) = target.split_once('#').ok_or(MissingSelection)?;
    let key = doc
        .strip_prefix(&format!("spec://{}/", node.coordinate()))
        .ok_or(PrerequisiteMissing)?;
    vibe_safefs::split_relative(key).map_err(|_| UnsafePath)?;
    let xml = format!("vibevm/vibespecs/{key}.xml");
    let md = format!("vibevm/vibespecs/{key}.md");
    let has_xml = p.read_source_bytes(&xml).map_err(|_| UnsafePath)?.is_some();
    let has_md = p.read_source_bytes(&md).map_err(|_| UnsafePath)?.is_some();
    match (has_xml, has_md) {
        (true, false) => Ok(xml),
        (false, true) => Ok(md),
        _ => Err(PrerequisiteMissing),
    }
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE"
)]
pub(crate) fn promotion_prerequisites(root: &Path, target: &str) -> Result<String> {
    let p = Project::open(root).map_err(|_| UnsafePath)?;
    let base = super::commit(&p).ok_or(PrerequisiteMissing)?;
    let path = destination(&p, target)?;
    let m = manifest(&p)?;
    if !m.requires.packages.iter().any(|r| {
        r.name == "vibesdd"
            && r.group
                .as_ref()
                .is_some_and(|g| crate::diagnose::is_vibesdd_group(g.as_str()))
    }) || !crate::diagnose::diagnose_held(&p)?.domains.iter().any(|r| {
        r.domain == "."
            && !r.installed.is_empty()
            && r.project_process.as_deref() == Some("vibesdd")
    }) {
        return Err(PrerequisiteMissing);
    }
    for file in ["vibe.toml", "vibe.lock", &path] {
        if blob(&p, &base, file)? != read(&p, file)? {
            return Err(PrerequisiteMissing);
        }
    }
    let bytes = read(&p, &path)?;
    let doc =
        super::projection::parse_native_baseline(&path, &bytes).map_err(|_| PrerequisiteMissing)?;
    if super::projection::emit_native_baseline(&path, &doc).as_bytes() != bytes {
        return Err(PrerequisiteMissing);
    }
    Ok(base)
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Import {
    pub file: String,
    pub track: WorkflowTrack,
    pub row: Value,
    pub base: String,
    pub path: String,
    pub title: String,
    pub request_hash: String,
}
impl Import {
    pub fn select(p: &Project, track: WorkflowTrack, file: &str) -> Result<Self> {
        let request_hash = sha256(&read(p, file).map_err(|_| MissingSelection)?);
        let (choice, report) = selection::verify(p, track, file)?;
        let base = promotion_prerequisites(p.root_path(), &choice.target)?;
        if choice.selection.subject_revision.as_ref() != Some(&base) {
            return Err(PrerequisiteMissing);
        }
        let row = if track == WorkflowTrack::Adopt {
            crate::tracks::adopt::selected_row(&choice, &report)?
        } else {
            let row = report
                .domains
                .into_iter()
                .filter_map(|d| d.import_preview)
                .filter(|v| v.domain == choice.domain)
                .flat_map(|v| v.candidates)
                .find(|r| {
                    r["locator"] == choice.selection.locator
                        && r["origin_space"] == choice.selection.origin_space
                        && r["target"] == choice.target
                        && r["mapping"] == "proposed"
                })
                .ok_or(MissingSelection)?;
            for path in [
                Self::field(&row, "source_path")?.to_owned(),
                crate::diagnose::join(
                    if choice.domain == "." {
                        ""
                    } else {
                        &choice.domain
                    },
                    "observations/import.json",
                ),
            ] {
                if blob(p, &base, &path)? != read(p, &path)? {
                    return Err(PrerequisiteMissing);
                }
            }
            row
        };
        if sha256(&read(p, file)?) != request_hash {
            return Err(MissingSelection);
        }
        let title = format!(
            "{:?} {} from {}; accept {}: {}",
            track,
            choice.target,
            choice.selection.locator,
            choice.selection.answer,
            choice.selection.rationale
        );
        let selected = Self {
            file: file.into(),
            track,
            row,
            base,
            path: destination(p, &choice.target)?,
            title,
            request_hash,
        };
        selected.projection(p)?;
        Ok(selected)
    }
    fn id(&self, w: &Workflow) -> String {
        format!(
            "{}-{}",
            if self.track == WorkflowTrack::Adopt {
                "adopt"
            } else {
                "import"
            },
            w.session_id
        )
    }
    fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
        v[k].as_str().ok_or(InvalidState)
    }
    pub(super) fn attr(&self, k: &str) -> Result<&str> {
        Self::field(&self.row, k)
    }
    pub(super) fn split(&self) -> Result<(&str, &str)> {
        self.attr("target")?.split_once('#').ok_or(InvalidState)
    }
    pub fn stage(&self, p: &Project, id: &str) -> Result<String> {
        let (parent, key) = self.split()?;
        let body = self.row["paragraphs"]
            .as_array()
            .ok_or(InvalidState)?
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n\n");
        let projection = self.projection(p)?;
        let argv = if projection.class == vibe_requirements::change::OperationClass::Replace {
            json!([
                "vibe",
                "change",
                "op",
                "replace",
                "--change",
                id,
                "--op-id",
                "op-import",
                "--target",
                projection.target,
                "--from-current",
                "--pin"
            ])
        } else {
            json!([
                "vibe",
                "change",
                "op",
                "add",
                "--change",
                id,
                "--op-id",
                "op-import",
                "--target",
                self.attr("target")?,
                "--parent",
                parent,
                "--title",
                self.attr("title")?,
                "--body",
                body,
                "--kind",
                "req",
                "--key",
                key,
                "--pin"
            ])
        };
        Ok(format!(
            "Run this argv, then author the exact typed operation body at vibevm/vibespecs/changes/{id}/payload/op-import.xml (never the live document):\n{argv}\n{}",
            projection.payload()
        ))
    }
    pub fn verify(&self, p: &Project) -> Result<()> {
        let current = Self::select(p, self.track, &self.file).map_err(|_| StaleApproval)?;
        if current.row != self.row
            || current.base != self.base
            || current.request_hash != self.request_hash
            || current.title != self.title
            || current.path != self.path
        {
            return Err(StaleApproval);
        }
        Ok(())
    }
    pub fn effect(
        &self,
        p: &Project,
        w: &Workflow,
        model: &ChangeModel,
        docs: &DocumentSet,
        eval: &FoldEvaluation,
    ) -> Result<EffectManifest> {
        self.verify(p)?;
        let [op] = model.operations.as_slice() else {
            return Err(InvalidState);
        };
        let [unit] = model.payload.as_slice() else {
            return Err(InvalidState);
        };
        let projection = self.projection(p)?;
        if model.id != self.id(w)
            || model.manifest.title() != self.title
            || !model.diagnostics.is_empty()
            || op.class != projection.class
            || op.base != projection.base
            || op.target != projection.target
            || op.parent != projection.parent
            || op.id != "op-import"
            || unit.bytes != projection.payload().as_bytes()
            || unit.section != projection.section
        {
            return Err(InvalidState);
        }
        let [(key, after)] = eval.documents.iter().collect::<Vec<_>>()[..] else {
            return Err(InvalidState);
        };
        let doc = docs.get(key).ok_or(InvalidState)?;
        if doc.path != self.path
            || blob(p, &self.base, &doc.path)? != doc.bytes
            || eval.writable_preview != WritablePreview::CheckedOk
            || eval
                .plan
                .operations
                .iter()
                .map(|op| op.outcome)
                .ne([OperationOutcome::Apply])
        {
            return Err(StaleApproval);
        }
        let dir = format!("vibevm/vibespecs/changes/{}", model.id);
        let mut tests = Vec::new();
        for (path, bound) in [
            ("change.toml", None),
            ("intent.md", None),
            ("acceptance.md", None),
            (
                "delta.toml",
                model.delta_text.as_ref().map(String::as_bytes),
            ),
            (&unit.path, Some(unit.bytes.as_slice())),
        ] {
            let path = format!("{dir}/{path}");
            let bytes = read(p, &path)?;
            if bound.is_some_and(|b| b != bytes) {
                return Err(StaleApproval);
            }
            tests.push(ArtifactDigest {
                path,
                sha256: sha256(&bytes),
            })
        }
        if self.track == WorkflowTrack::Adopt {
            tests.extend(crate::tracks::adopt::work(self, p, model, false)?);
        }
        Ok(EffectManifest {
            schema: 1,
            action: EffectAction::Promote,
            selection: Some(self.request_hash.clone()),
            gate_reason: self.title.clone(),
            project: model.manifest.coordinate().into(),
            destination: "private".into(),
            session_id: w.session_id.clone(),
            step_id: OWNER.into(),
            base_revision: self.base.clone(),
            candidate_sha256: vec![self.attr("source_sha256")?.into()],
            fold: vec![FileEffect {
                path: doc.path.clone(),
                before: Some(sha256(&doc.bytes)),
                after: Some(sha256(
                    super::projection::emit_native_baseline(&doc.path, after).as_bytes(),
                )),
            }],
            cleanup: vec![],
            deslop_diffs: None,
            tests,
            witnesses: vec![],
            skeptic: vec![],
        })
    }
}
use crate::{
    frontier::issue,
    portable::Bundle,
    state::{MutationRequest, Operation},
};
impl Import {
    pub fn begin(&self, p: &Project, w: &mut Workflow) -> Result<()> {
        let id = self.id(w);
        let dir = format!("vibevm/vibespecs/changes/{id}");
        if w.base_revision != self.base
            || p.dir_if_present(&["vibevm", "vibespecs", "changes", &id])
                .map_err(|_| UnsafePath)?
                .is_some()
        {
            return Err(StaleApproval);
        }
        issue(
            w,
            "create-import",
            json!([
                "vibe",
                "change",
                "new",
                "--id",
                id,
                "--title",
                self.title,
                "--slug",
                "selected-import"
            ])
            .to_string(),
            vec![dir],
            &json!({"change_id":id}).to_string(),
        );
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &self,
        p: &Project,
        req: &MutationRequest,
        w: &mut Workflow,
        approval: &mut Option<String>,
        b: &mut Bundle,
        evidence: Option<&[u8]>,
        proof: Option<&[u8]>,
        today: &str,
    ) -> Result<()> {
        use vibe_requirements::change::{
            plan_fold, read_change_model, read_documents, review::review_change,
        };
        let id = self.id(w);
        let dir = format!("vibevm/vibespecs/changes/{id}");
        let ack = evidence
            .map(serde_json::from_slice::<Value>)
            .transpose()
            .map_err(|_| InvalidState)?;
        let selected = vibe_workspace::Workspace::discover_selected(p.root_path())
            .map_err(|_| PrerequisiteMissing)?;
        if super::commit(p).as_ref() != Some(&self.base) {
            return Err(StaleApproval);
        }
        match w.step_id.as_str() {
            "create-import" => {
                self.verify(p)?;
                let model = read_change_model(&selected, &id).map_err(|_| PrerequisiteMissing)?;
                if ack != Some(json!({"change_id":id}))
                    || model.manifest.title() != self.title
                    || !model.operations.is_empty()
                {
                    return Err(InvalidState);
                }
                let stage = self.stage(p, &model.id)?;
                if self.track == WorkflowTrack::Adopt {
                    crate::tracks::adopt::work(self, p, &model, true)?;
                }
                issue(
                    w,
                    "stage-import",
                    stage,
                    vec![dir],
                    "Pinned op-import with the issued base and exact selected typed payload; ACK {\"observe\":true}",
                );
            }
            "stage-import" | OWNER | "plan-import" | "build-adopt" => {
                let model = read_change_model(&selected, &id).map_err(|_| StaleApproval)?;
                let docs = read_documents(&selected, &model).map_err(|_| StaleApproval)?;
                let eval = plan_fold(&model, &docs, false);
                let effect = self
                    .effect(p, w, &model, &docs, &eval)
                    .map_err(|e| if approval.is_some() { StaleApproval } else { e })?;
                let digest = effect.digest()?;
                if approval.as_ref().is_some_and(|a| a != &digest) {
                    return Err(StaleApproval);
                }
                let review = review_change(
                    &selected,
                    &id,
                    Some(&self.base),
                    false,
                    today,
                    &vibe_trace::providers::HostTraceCoverage,
                )
                .map_err(|_| StaleApproval)?;
                if review.target_oid.as_ref() != Some(&self.base)
                    || review.aggregate_freshness != vibe_requirements::change::Freshness::Fresh
                    || review.writable_preview != WritablePreview::CheckedOk
                    || !review.open_questions.is_empty()
                {
                    return Err(StaleApproval);
                }
                if proof.is_none() && ack != Some(json!({"observe":true})) {
                    return Err(InvalidState);
                }
                let effect_dir = format!("effects/{digest}");
                b.insert(
                    format!("{effect_dir}/effect_manifest.json"),
                    effect.canonical_bytes()?,
                );
                *approval = Some(digest.clone());
                let check = format!(
                    "vibe change review {id} --against {}\nvibe change check {id} --against {}",
                    self.base, self.base
                );
                if w.step_id == "build-adopt" && !crate::tracks::adopt::build(self, p, w, b)? {
                    return Ok(());
                }
                if w.step_id == "plan-import" {
                    issue(
                        w,
                        "apply-import",
                        format!("vibe change apply {id}"),
                        vec![self.path.clone()],
                        "Document equals the approved postimage; ACK {\"observe\":true}",
                    );
                } else if w.step_id != "build-adopt"
                    && w.control_level != ControlLevel::Yolo
                    && proof.is_none()
                {
                    issue(
                        w,
                        OWNER,
                        format!(
                            "{}\n{check}\n{}",
                            effect.decision_sheet()?,
                            self.projection(p)?.payload()
                        ),
                        vec![],
                        &digest,
                    );
                    w.outcome = StepOutcome::AwaitingOwner;
                } else {
                    if proof.is_some()
                        && !matches!(&req.op,Operation::Decide{expected_manifest_sha256,..} if expected_manifest_sha256==&digest)
                    {
                        return Err(StaleApproval);
                    }
                    if w.step_id != "build-adopt" {
                        let r = crate::frontier::recipe::receipt(w, &effect, proof)?;
                        b.insert(
                            format!("{effect_dir}/receipt.json"),
                            crate::state::canonical(&r).map_err(|e| e.code)?,
                        );
                        if self.track == WorkflowTrack::Adopt {
                            issue(w, "build-adopt", "Run original characterization and selected acceptance against the scoped implementation; ACK {\"observe\":true}.".into(), self.build_area()?, "A locally observed matching run");
                            return Ok(());
                        }
                    }
                    issue(
                        w,
                        "plan-import",
                        format!(
                            "{check}\nvibe change apply {id} --plan-only\n{}",
                            effect.decision_sheet()?
                        ),
                        vec![],
                        "Checked fresh pins; unchanged baseline; ACK {\"observe\":true}",
                    );
                }
                w.prompt.as_mut().ok_or(InvalidState)?.gate_class = GateClass::Architectural;
            }
            "apply-import" | "close-import" => {
                let digest = approval.as_ref().ok_or(InvalidState)?;
                let effect: EffectManifest = serde_json::from_slice(
                    b.get(&format!("effects/{digest}/effect_manifest.json"))
                        .ok_or(InvalidState)?,
                )
                .map_err(|_| InvalidState)?;
                if ack != Some(json!({"observe":true}))
                    || effect.digest()? != *digest
                    || effect.fold.first().and_then(|r| r.after.as_ref())
                        != Some(&sha256(&read(p, &self.path)?))
                {
                    return Err(StaleApproval);
                }
                if w.step_id == "apply-import" {
                    issue(
                        w,
                        "close-import",
                        format!("vibe change close {id}"),
                        vec![format!("{dir}/closure.toml")],
                        "Matching native closure; ACK {\"observe\":true}",
                    );
                } else {
                    let bytes = read(p, &format!("{dir}/closure.toml"))?;
                    let closure = vibe_core::manifest::change::ClosureRecord::parse_str(
                        std::str::from_utf8(&bytes).map_err(|_| StaleApproval)?,
                    )
                    .map_err(|_| StaleApproval)?;
                    let model = read_change_model(&selected, &id).map_err(|_| StaleApproval)?;
                    let projection = self.projection(p)?;
                    if closure.change != id
                        || closure.delta_identity != model.delta_identity
                        || !matches!(closure.operations.as_slice(),[op] if op.id=="op-import" && op.target==projection.target && op.base.as_deref()==projection.base.as_wire() && op.result.as_deref()==Some(&vibe_specdoc::unit_digest(&projection.section)))
                    {
                        return Err(StaleApproval);
                    }
                    w.predecessor_step_id = Some(w.step_id.clone());
                    w.step_id = if self.track == WorkflowTrack::Adopt {
                        "next-cohort"
                    } else {
                        "complete"
                    }
                    .into();
                    w.outcome = StepOutcome::Completed;
                    w.prompt = None;
                }
            }
            _ => return Err(InvalidState),
        }
        Ok(())
    }
}
