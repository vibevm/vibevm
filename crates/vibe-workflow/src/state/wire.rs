//! Closed wire documents shared by the persistence and transition layers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
use crate::{
    error::{WorkflowErrorCode::*, WorkflowRefusal},
    model::*,
    portable::Bundle,
    prompt::StepPrompt,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Result<T> = std::result::Result<T, WorkflowRefusal>;
pub(crate) fn check(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(InvalidState.into()) }
}
pub(crate) fn parse<T, E>(v: std::result::Result<T, E>) -> Result<T> {
    v.map_err(|_| InvalidState.into())
}
/// Digest the exact bytes acquired for evaluation.
/// ```
/// use vibe_workflow::state::sha256;
/// assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
/// ```
pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub(crate) fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
/// Derive a consumer-scoped stable creation ID.
/// ```
/// assert!(vibe_workflow::state::session_id("").is_err());
/// ```
pub fn session_id(key: &str) -> Result<String> {
    check(!key.is_empty())?;
    Ok(format!("wf-{}", sha256(key.as_bytes())))
}
pub(crate) fn valid_id(s: &str) -> bool {
    s.strip_prefix("wf-").is_some_and(digest)
}
fn no_float(v: &Value) -> bool {
    match v {
        Value::Number(n) => !n.is_f64(),
        Value::Array(a) => a.iter().all(no_float),
        Value::Object(o) => o.values().all(no_float),
        _ => true,
    }
}
pub(crate) fn canonical(v: &impl Serialize) -> Result<Vec<u8>> {
    let mut v = parse(serde_json::to_value(v))?;
    check(no_float(&v))?;
    v.sort_all_objects();
    parse(serde_json::to_vec(&v))
}

/// Semantic arguments; delivery paths and formatting never enter the digest.
/// ```
/// use vibe_workflow::state::{Operation, NextAction};
/// let op = Operation::Next { action: NextAction::Issue, evidence_sha256: None, selections: Default::default(), verdict_input: None };
/// assert_eq!(serde_json::to_value(op).unwrap()["op"], "next");
/// ```
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(
    tag = "op",
    content = "args",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
pub enum Operation {
    Start {
        creation_key: String,
        track: WorkflowTrack,
        control_level: ControlLevel,
        storage: StorageKind,
        destination_id: String,
    },
    Next {
        action: NextAction,
        #[serde(skip_serializing_if = "Option::is_none")]
        evidence_sha256: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        selections: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        verdict_input: Option<VerdictInput>,
    },
    Decide {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pending_token: Option<String>,
        actor: String,
        expected_manifest_sha256: String,
        proof_sha256: String,
    },
    Move {
        storage: StorageKind,
        destination_id: String,
    },
    Adopt {
        imported_commit_sha256: String,
    },
}
/// Issuing and acknowledging a prompt are distinct operations.
/// ```
/// assert_eq!(serde_json::to_value(vibe_workflow::state::NextAction::Ack).unwrap(), "ack");
/// ```
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NextAction {
    Issue,
    Ack,
}
/// An adapter-independent request and the token against which it was issued.
/// ```
/// use vibe_workflow::state::MutationRequest;
/// assert!(serde_json::from_str::<MutationRequest>("{}").is_err());
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "RequestWire")]
pub struct MutationRequest {
    pub schema: u32,
    pub session_id: String,
    pub expected_predecessor: Option<String>,
    pub issued_generation: Option<u64>,
    #[serde(flatten)]
    pub op: Operation,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestWire {
    schema: u32,
    session_id: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    expected_predecessor: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    issued_generation: Option<u64>,
    op: String,
    args: Value,
}
impl TryFrom<RequestWire> for MutationRequest {
    type Error = WorkflowRefusal;
    fn try_from(w: RequestWire) -> Result<Self> {
        let op = parse(serde_json::from_value(
            serde_json::json!({"op":w.op,"args":w.args}),
        ))?;
        let r = Self {
            schema: w.schema,
            session_id: w.session_id,
            expected_predecessor: w.expected_predecessor,
            issued_generation: w.issued_generation,
            op,
        };
        r.validate()?;
        Ok(r)
    }
}
impl MutationRequest {
    pub fn canonical_bytes(&self) -> Result<Vec<u8>> {
        self.validate()?;
        canonical(self)
    }
    fn validate(&self) -> Result<()> {
        check(self.schema == 1 && valid_id(&self.session_id))?;
        if let Operation::Start { creation_key, .. } = &self.op {
            check(
                session_id(creation_key)? == self.session_id
                    && self.expected_predecessor.is_none()
                    && self.issued_generation.is_none(),
            )?;
        } else {
            check(
                self.expected_predecessor
                    .as_ref()
                    .is_some_and(|s| !s.is_empty())
                    && self.issued_generation.is_some_and(|n| n > 0),
            )?;
        }
        check(match &self.op {
            Operation::Start {
                storage,
                destination_id,
                ..
            }
            | Operation::Move {
                storage,
                destination_id,
            } => match storage {
                StorageKind::Private => destination_id == "private",
                StorageKind::Shared => destination_id == "shared",
                StorageKind::Custom => vibe_safefs::ensure_safe_component(destination_id).is_ok(),
            },
            Operation::Next {
                action,
                evidence_sha256,
                selections,
                verdict_input,
            } => {
                evidence_sha256.as_deref().is_none_or(digest)
                    && (!matches!(action, NextAction::Issue)
                        || (evidence_sha256.is_none()
                            && selections.is_empty()
                            && verdict_input.is_none()))
                    && selections
                        .iter()
                        .all(|(k, v)| !k.is_empty() && !v.is_empty())
                    && verdict_input.as_ref().is_none_or(VerdictInput::is_valid)
            }
            Operation::Decide {
                actor,
                expected_manifest_sha256,
                proof_sha256,
                pending_token,
            } => {
                !actor.is_empty()
                    && digest(expected_manifest_sha256)
                    && digest(proof_sha256)
                    && pending_token.as_deref().is_none_or(digest)
            }
            Operation::Adopt {
                imported_commit_sha256,
            } => digest(imported_commit_sha256),
        })
    }
}
/// The portable workflow view stored in each immutable generation.
/// ```
/// use vibe_workflow::state::Workflow;
/// fn current_step(view: &Workflow) -> &str { &view.step_id }
/// ```
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workflow {
    pub schema: u32,
    pub session_id: String,
    pub track: WorkflowTrack,
    pub control_level: ControlLevel,
    pub step_id: String,
    pub predecessor_step_id: Option<String>,
    pub base_revision: String,
    pub outcome: StepOutcome,
    pub prompt: Option<StepPrompt>,
    pub repair_history: Vec<String>,
    pub max_retries: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidates {
    schema: u32,
    candidates: Vec<Candidate>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    id: String,
    candidate_sha256: String,
    source_path: String,
    evidence_refs: Vec<Evidence>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    path: String,
    subject_revision: String,
}
fn document<T: DeserializeOwned>(b: &Bundle, name: &str) -> Result<T> {
    parse(toml::from_str(parse(std::str::from_utf8(
        b.get(name).ok_or(InvalidState)?,
    ))?))
}
pub(super) fn selected_candidates(b: &Bundle) -> Result<Vec<(String, String)>> {
    let c: Candidates = document(b, "candidates.toml")?;
    Ok(c.candidates
        .into_iter()
        .map(|row| (row.source_path, row.candidate_sha256))
        .collect())
}

pub(crate) fn workflow(b: &Bundle, id: &str) -> Result<Workflow> {
    check(!b.contains_key("commit.json"))?;
    workflow_payload(b, id)
}
pub(super) fn workflow_payload(b: &Bundle, id: &str) -> Result<Workflow> {
    let w: Workflow = document(b, "workflow.toml")?;
    let c: Candidates = document(b, "candidates.toml")?;
    check(
        w.schema == 1
            && c.schema == 1
            && w.session_id == id
            && !w.step_id.is_empty()
            && !w.base_revision.is_empty()
            && w.max_retries == 3
            && w.repair_history.iter().all(|s| digest(s)),
    )?;
    if let Some(p) = &w.prompt {
        check(
            p.session_id == id
                && p.step_id == w.step_id
                && p.predecessor_step_id == w.predecessor_step_id,
        )?;
        for path in p.read_files.iter().chain(&p.write_area) {
            parse(vibe_safefs::split_relative(path))?;
        }
    }
    let mut allowed = BTreeSet::from([
        "commit.json",
        "workflow.toml",
        "candidates.toml",
        "effect_manifest.json",
        "receipt.json",
        "execution_tree.json",
    ]);
    let mut ids = BTreeSet::new();
    for row in &c.candidates {
        check(!row.id.is_empty() && ids.insert(&row.id) && digest(&row.candidate_sha256))?;
        parse(vibe_safefs::split_relative(&row.source_path))?;
        for e in &row.evidence_refs {
            parse(vibe_safefs::split_relative(&e.path))?;
            check(
                e.path.starts_with("evidence/")
                    && !e.subject_revision.is_empty()
                    && b.contains_key(&e.path),
            )?;
            allowed.insert(&e.path);
        }
    }
    check(
        b.keys()
            .all(|p| allowed.contains(p.as_str()) || crate::decision::effect_member(b, p)),
    )?;
    Ok(w)
}
