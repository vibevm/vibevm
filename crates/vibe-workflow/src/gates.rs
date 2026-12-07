//! Snapshot a selected recipe. The recipe is local execution context, never a transport document.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL");
use crate::{
    decision::{
        ArtifactDigest, EffectAction as Action, EffectManifest, FileEffect, Receipt, valid_path,
    },
    error::WorkflowErrorCode::{self as Error, *},
    model::{ApprovalProvenance as Provenance, ControlLevel, GateClass},
    portable::{Bundle, git},
    state::{canonical, sha256},
};
use serde::Deserialize;
use specmark::spec;
use std::collections::BTreeSet;
use vibe_core::manifest::Manifest;
use vibe_safefs::Project;
use vibe_specdoc::{UnitKind, doc::Section};

type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GatePlan {
    AwaitingOwner,
    Automatic(Provenance),
}
/// A selected target and an independently granted local custom root, if applicable.
#[derive(Clone, Copy)]
pub enum Destination<'a> {
    Private,
    Shared,
    Custom(&'a Project),
}
/// One planned file transformation. `patch` is a held full-file replacement hunk
/// with an exact preimage (null for creation), never a caller's asserted after digest.
#[derive(Clone)]
pub struct StagedFile {
    pub path: String,
    pub patch: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hunk {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    before: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    replacement: Option<Vec<u8>>,
}
/// References from the independent local evidence producer, not wire attestations.
/// Each approved hash is compared to bytes acquired from that producer's held root.
#[derive(Default)]
pub struct Evidence {
    pub subject_revision: String,
    pub witnesses: Vec<ArtifactDigest>,
    pub skeptic: Vec<ArtifactDigest>,
    pub selection: Option<ArtifactDigest>,
}
/// Inputs chosen by the local recipe. No class, approval, actor, or HEAD override.
/// `operation` is the native recipe step (not an agent-proposed label). It can
/// require a higher gate but cannot waive checks on the actual staged changes.
pub enum RecipeStep<'a> {
    /// A locally selected, closed recipe step (not decoded from a receipt).
    Builtin(Action),
    /// Resolve the operation from the selected consumer's validated change model on every observation.
    Native { change: &'a str, operation: &'a str },
}
impl RecipeStep<'_> {
    fn resolve(&self, consumer: &Project) -> Result<Action> {
        let (change, operation) = match self {
            Self::Builtin(action) => return Ok(*action),
            Self::Native { change, operation } => (change, operation),
        };
        use vibe_requirements::change::{HeldChange, OperationClass::*};
        let selected = vibe_workspace::Workspace::discover_selected(consumer.root_path())
            .map_err(|_| PrerequisiteMissing)?;
        let held = HeldChange::open(&selected, change).map_err(|_| PrerequisiteMissing)?;
        let read = held.read_model().map_err(|_| InvalidState)?;
        if !read.model().diagnostics.is_empty() {
            return Err(InvalidState);
        }
        let op = read
            .model()
            .operations
            .iter()
            .find(|o| o.id == *operation)
            .ok_or(InvalidState)?;
        let action = match op.class {
            Remove if op.heir.is_some() => Action::Merge,
            Remove => Action::Retire,
            Add | AddDoc => Action::Promote,
            Move | Rename => Action::BoundarySelection,
            Replace | Retext => Action::NoncontractUpdate,
        };
        read.recheck().map_err(|_| StaleApproval)?;
        Ok(action)
    }
}
pub struct Recipe<'a> {
    pub consumer: &'a Project,
    pub staging: &'a Project,
    pub evidence_root: &'a Project,
    pub destination: Destination<'a>,
    pub operation: RecipeStep<'a>,
    pub session_id: String,
    pub step_id: String,
    pub candidates: Vec<String>,
    pub fold: Vec<StagedFile>,
    pub cleanup: Vec<StagedFile>,
    pub tests: Vec<String>,
    pub evidence: Evidence,
}
/// Only `Recipe::observe` constructs this capability. Portable data cannot reconstruct it.
pub struct ObservedEffect {
    manifest: EffectManifest,
    class: GateClass,
}
impl ObservedEffect {
    pub(crate) fn deslop(manifest: EffectManifest) -> Result<Self> {
        manifest.canonical_bytes()?;
        Ok(Self {
            manifest,
            class: GateClass::Architectural,
        })
    }
    pub fn manifest(&self) -> &EffectManifest {
        &self.manifest
    }
    pub fn class(&self) -> GateClass {
        self.class
    }
    pub fn plan(&self, level: ControlLevel) -> GatePlan {
        gate_plan(level, self)
    }
}
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
fn gate_plan(level: ControlLevel, e: &ObservedEffect) -> GatePlan {
    match (level, e.class) {
        (ControlLevel::Strict, _) | (ControlLevel::YoloArchGuard, GateClass::Architectural) => {
            GatePlan::AwaitingOwner
        }
        (ControlLevel::YoloArchGuard, GateClass::Routine) => {
            GatePlan::Automatic(Provenance::AutoRoutine)
        }
        (ControlLevel::Yolo, _) => GatePlan::Automatic(Provenance::AutoYolo),
    }
}
fn read(p: &Project, path: &str) -> Result<Option<Vec<u8>>> {
    valid_path(path)?;
    let mut parent = p.root_dir().map_err(|_| UnsafePath)?;
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        crate::portable::check_alias(p, &parent, part).map_err(|_| UnsafePath)?;
        if parts.peek().is_none() {
            return p
                .read_file_snapshot_bounded_in(&parent, part, 16 << 20)
                .map(|s| s.map(|s| s.bytes))
                .map_err(|_| UnsafePath);
        }
        let Some(child) = parent.open_child_checked(part).map_err(|_| UnsafePath)? else {
            return Ok(None);
        };
        parent = child;
    }
    Err(UnsafePath)
}
fn required(p: &Project, path: &str) -> Result<Vec<u8>> {
    read(p, path)?.ok_or(PrerequisiteMissing)
}
fn artifact(p: &Project, path: &str) -> Result<ArtifactDigest> {
    Ok(ArtifactDigest {
        path: path.into(),
        sha256: sha256(&required(p, path)?),
    })
}
fn verified(p: &Project, a: &ArtifactDigest) -> Result<Vec<u8>> {
    let bytes = required(p, &a.path)?;
    if sha256(&bytes) != a.sha256 {
        return Err(StaleApproval);
    }
    Ok(bytes)
}
fn revision(p: &Project) -> Result<String> {
    let check = || {
        if Project::open(p.root_path())
            .and_then(|p| p.root_identity())
            .ok()
            == Some(p.root_identity().map_err(|_| UnsafePath)?)
        {
            Ok(())
        } else {
            Err(UnsafePath)
        }
    };
    check()?;
    let out = git(p.root_path())
        .args(["rev-parse", "--verify", "HEAD^{commit}"])
        .output()
        .map_err(|_| PrerequisiteMissing)?;
    check()?;
    let id = std::str::from_utf8(&out.stdout)
        .map_err(|_| InvalidState)?
        .trim_end();
    if !out.status.success()
        || !matches!(id.len(), 40 | 64)
        || !id.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(PrerequisiteMissing);
    }
    Ok(id.into())
}
fn promises(path: &str, bytes: Option<&[u8]>) -> Option<BTreeSet<String>> {
    fn sections(rows: &[Section], out: &mut BTreeSet<String>) {
        for s in rows {
            if matches!(
                s.kind,
                Some(UnitKind::Req | UnitKind::Principle | UnitKind::Prop | UnitKind::Scenario)
            ) {
                out.extend(s.id.clone().or_else(|| s.key.clone()));
            }
            sections(&s.sections, out);
        }
    }
    let Some(bytes) = bytes else {
        return Some(BTreeSet::new());
    };
    let text = std::str::from_utf8(bytes).ok()?;
    let doc = if path.ends_with(".xml") {
        vibe_specdoc::from_xml(text)
    } else if path.ends_with(".md") {
        vibe_specdoc::from_markdown(text)
    } else {
        return None;
    }
    .ok()?;
    let mut ids = BTreeSet::new();
    sections(&doc.sections, &mut ids);
    let md = vibe_specdoc::to_markdown(&doc);
    let facts = progress_core::parse::parse_document(path, &md);
    ids.extend(
        facts
            .blocks
            .into_iter()
            .flat_map(|b| b.facts)
            .filter_map(|f| f.id),
    );
    Some(ids)
}
#[derive(Default)]
struct Impact {
    promotion: bool,
    retirement: bool,
    deletion: bool,
    ambiguous: bool,
}
impl Impact {
    fn file(&mut self, path: &str, before: Option<&[u8]>, after: Option<&[u8]>) {
        self.deletion |= after.is_none();
        if let (Some(old), Some(new)) = (promises(path, before), promises(path, after)) {
            self.promotion |= !new.is_subset(&old);
            self.retirement |= !old.is_subset(&new);
            self.ambiguous |= !old.is_empty() || !new.is_empty();
        }
        // Only a reversible private scratch edit has known non-contract placement.
        self.ambiguous |= !path.starts_with(".vibe/notes/") || !path.ends_with(".txt");
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    selected: bool,
    candidate_sha256: String,
    project: String,
    subject_revision: String,
    session_id: String,
    step_id: String,
}
impl Recipe<'_> {
    fn files(&self, rows: &[StagedFile], impact: &mut Impact) -> Result<Vec<FileEffect>> {
        rows.iter()
            .map(|row| {
                let before = read(self.consumer, &row.path)?;
                let h: Hunk = serde_json::from_slice(&required(self.staging, &row.patch)?)
                    .map_err(|_| InvalidState)?;
                let digest = before.as_deref().map(sha256);
                if h.before != digest {
                    return Err(StaleApproval);
                }
                impact.file(&row.path, before.as_deref(), h.replacement.as_deref());
                Ok(FileEffect {
                    path: row.path.clone(),
                    before: digest,
                    after: h.replacement.as_deref().map(sha256),
                })
            })
            .collect()
    }
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
    pub fn observe(&self) -> Result<ObservedEffect> {
        let base = revision(self.consumer)?;
        let operation = self.operation.resolve(self.consumer)?;
        let raw = required(self.consumer, Manifest::FILENAME)?;
        let project = Manifest::parse_str(std::str::from_utf8(&raw).map_err(|_| InvalidState)?)
            .map_err(|_| InvalidState)?
            .consumer_node()
            .ok_or(PrerequisiteMissing)?
            .coordinate();
        let destination = match self.destination {
            Destination::Private => "private".into(),
            Destination::Shared => "shared".into(),
            Destination::Custom(p) => {
                format!("custom:{}", p.identity_token().map_err(|_| UnsafePath)?)
            }
        };
        vibe_safefs::judge_selection(self.candidates.iter().map(String::as_str))
            .map_err(|_| UnsafePath)?;
        let candidates = self
            .candidates
            .iter()
            .map(|p| artifact(self.consumer, p).map(|a| a.sha256))
            .collect::<Result<Vec<_>>>()?;
        let mut impact = Impact::default();
        let fold = self.files(&self.fold, &mut impact)?;
        let cleanup = self.files(&self.cleanup, &mut impact)?;
        let needs_selection = impact.promotion || operation == Action::Promote;
        let selection = self
            .evidence
            .selection
            .as_ref()
            .map(|a| {
                let s: Selection = serde_json::from_slice(&verified(self.evidence_root, a)?)
                    .map_err(|_| InvalidState)?;
                if s.subject_revision != base
                    || s.project != project
                    || s.session_id != self.session_id
                    || s.step_id != self.step_id
                    || !candidates.contains(&s.candidate_sha256)
                {
                    return Err(StaleApproval);
                }
                Ok(s.selected.then_some(a.sha256.clone()))
            })
            .transpose()?
            .flatten();
        if needs_selection && selection.is_none() {
            return Err(MissingSelection);
        }
        let destructive = impact.retirement
            || impact.deletion
            || matches!(
                operation,
                Action::Retire | Action::Merge | Action::Demote | Action::DestructiveDelete
            );
        if destructive && self.evidence.skeptic.is_empty() {
            return Err(SkepticRequired);
        }
        if destructive && self.evidence.witnesses.is_empty() {
            return Err(BehavioralWitnessMissing);
        }
        let evidence = &self.evidence;
        for a in evidence.skeptic.iter().chain(&evidence.witnesses) {
            if evidence.subject_revision != base || verified(self.evidence_root, a)?.is_empty() {
                return Err(StaleApproval);
            }
        }
        let action = if matches!(self.destination, Destination::Shared) {
            Action::Publish
        } else if !matches!(operation, Action::Diagnose | Action::NoncontractUpdate) {
            operation
        } else if impact.promotion {
            Action::Promote
        } else if impact.retirement {
            Action::Retire
        } else if impact.deletion {
            Action::DestructiveDelete
        } else if !fold.is_empty() || !cleanup.is_empty() {
            Action::NoncontractUpdate
        } else {
            operation
        };
        let class = if matches!(action, Action::Diagnose | Action::NoncontractUpdate)
            && !impact.ambiguous
        {
            GateClass::Routine
        } else {
            GateClass::Architectural
        };
        let reason = if impact.ambiguous && action == Action::NoncontractUpdate {
            "contract impact not excluded".into()
        } else {
            serde_json::to_value(action)
                .map_err(|_| InvalidState)?
                .as_str()
                .ok_or(InvalidState)?
                .to_owned()
        };
        let manifest = EffectManifest {
            schema: 1,
            action,
            selection,
            gate_reason: reason,
            project,
            destination,
            session_id: self.session_id.clone(),
            step_id: self.step_id.clone(),
            base_revision: base,
            candidate_sha256: candidates,
            fold,
            cleanup,
            tests: self
                .tests
                .iter()
                .map(|p| artifact(self.consumer, p))
                .collect::<Result<_>>()?,
            deslop_diffs: None,
            witnesses: evidence.witnesses.clone(),
            skeptic: evidence.skeptic.clone(),
        };
        manifest.canonical_bytes()?;
        Ok(ObservedEffect { manifest, class })
    }
    /// Enrollment projects package files; those are not edits to consumer promises.
    /// Observe only the closed bridge recipe, including each staged preimage.
    pub(crate) fn enrollment(&self) -> Result<ObservedEffect> {
        let mut actual = self.observe()?;
        let (files, selected) = crate::tracks::bridge::proposal(self.consumer)?;
        let fold = self.files(&files, &mut Impact::default())?;
        if !selected.iter().all(|(path, digest)| {
            fold.iter()
                .any(|f| f.path == *path && f.after.as_ref() == Some(digest))
        }) {
            return Err(StaleApproval);
        }
        actual.manifest.fold = fold;
        actual.manifest.action = Action::Enroll;
        actual.manifest.gate_reason =
            "Select vibesdd, install vibesdd@1.0.15 and working-rules@1.0.14".into();
        actual.class = GateClass::Architectural;
        actual.manifest.canonical_bytes()?;
        Ok(actual)
    }
    /// Rebuild at decision time; emit only automatic receipts. A pause can persist its manifest alone.
    pub fn record(&self, level: ControlLevel, expected: &str) -> Result<(GatePlan, Bundle)> {
        let actual = self.fresh(expected)?;
        actual.record(level, expected)
    }
}
impl ObservedEffect {
    pub(crate) fn record(&self, level: ControlLevel, expected: &str) -> Result<(GatePlan, Bundle)> {
        let actual = self;
        let plan = actual.plan(level);
        let manifest = actual.manifest.canonical_bytes()?;
        if sha256(&manifest) != expected {
            return Err(StaleApproval);
        }
        let dir = format!("effects/{expected}");
        let mut members = Bundle::from([(format!("{dir}/effect_manifest.json"), manifest)]);
        if let GatePlan::Automatic(provenance) = plan {
            let receipt = Receipt {
                schema: 1,
                effect_manifest_sha256: expected.into(),
                approval_mode: level,
                gate_class: actual.class,
                provenance,
                actor: "system".into(),
                proof: None,
            };
            members.insert(
                format!("{dir}/receipt.json"),
                canonical(&receipt).map_err(|e| e.code)?,
            );
        }
        Ok((plan, members))
    }
}
impl Recipe<'_> {
    /// Rebuild immediately before use. Freshness is necessary, never sufficient for human authorization.
    pub fn fresh(&self, expected: &str) -> Result<ObservedEffect> {
        let actual = self.observe()?;
        if actual.manifest.digest()? != expected {
            return Err(StaleApproval);
        }
        Ok(actual)
    }
    /// The callback is the point of local use; no receipt or deserialized actor is accepted here.
    pub fn apply_automatic<T>(
        &self,
        level: ControlLevel,
        expected: &str,
        apply: impl FnOnce(&ObservedEffect) -> T,
    ) -> Result<T> {
        let actual = self.fresh(expected)?;
        if actual.plan(level) == GatePlan::AwaitingOwner {
            return Err(ApprovalRequired);
        }
        Ok(apply(&actual))
    }
}
