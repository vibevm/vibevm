//! Translate workspace-scoped delivery arguments into kernel transitions.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");
use super::*;
use crate::{
    agentic::{BackendOutcome, InferenceBackend, InlineBackend, Intent},
    workflow_grant::WorkflowGrant,
};
use vibe_workflow::{
    control::ProjectPolicy,
    error::WorkflowErrorCode::*,
    frontier,
    model::VerdictInput,
    prompt::StepPrompt,
    state::{MutationRequest, NextAction, Operation, Store, session_id, sha256},
};

pub(super) struct Mutation(pub &'static str, pub &'static str, pub &'static str);
fn field(k: &str) -> Value {
    match k {
        "issued_generation" => json!({"type":"integer","minimum":0}),
        "adopt_import" => json!({"type":"boolean"}),
        "verdict_input" => json!({
            "type": "object",
            "required": ["verdict"],
            "properties": {
                "verdict": {"type": "string"},
                "summary": {"type": "string"},
                "evidence": {"type": "object"}
            },
            "additionalProperties": false
        }),
        "to" | "storage" => json!({"type":"string","enum":["private","shared","custom"]}),
        "track" => json!({"type":"string","enum":["bridge","upgrade","deslop","import","adopt"]}),
        "control_level" => json!({"type":"string","enum":["strict","yolo-arch-guard","yolo"]}),
        _ => json!({"type":"string"}),
    }
}
fn invalid(s: &str) -> ToolError {
    ToolError::InvalidArguments(s.into())
}
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
impl McpTool for Mutation {
    fn descriptor(&self) -> ToolDescriptor {
        let keys = self.1.split_whitespace().chain(self.2.split_whitespace());
        let properties: serde_json::Map<_, _> = keys.map(|k| (k.into(), field(k))).collect();
        let required: Vec<_> = self.1.split_whitespace().collect();
        let input_schema = json!({"type":"object","properties":properties,"required":required,"additionalProperties":false});
        ToolDescriptor {
            name: format!("workflow_{}", self.0),
            description: format!("Run workflow {} within the granted workspace.", self.0),
            input_schema,
        }
    }
    fn run(&self, a: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        let schema = self.descriptor().input_schema;
        for (k, v) in a
            .as_object()
            .ok_or_else(|| invalid("arguments must be an object"))?
        {
            let spec = schema["properties"]
                .get(k)
                .ok_or_else(|| invalid(&format!("{k}: unknown field")))?;
            let valid = match spec["type"].as_str() {
                Some("integer") => v.is_u64(),
                Some("boolean") => v.is_boolean(),
                Some("object") => v.is_object(),
                _ => v.is_string() && spec["enum"].as_array().is_none_or(|vs| vs.contains(v)),
            };
            if !valid {
                return Err(invalid(&format!("{k}: invalid value")));
            }
        }
        for k in self.1.split_whitespace() {
            if a.get(k).is_none() {
                return Err(invalid(&format!("missing field {k}")));
            }
        }
        let has = |k: &str| a.get(k).is_some();
        let adopt = a["adopt_import"] == true;
        if adopt && has("ack") {
            return Err(invalid("adopt_import conflicts with ack"));
        }
        if adopt && has("verdict_input") {
            return Err(invalid("adopt_import conflicts with verdict_input"));
        }
        if adopt != has("commit_digest") {
            return Err(invalid("commit_digest and adopt_import require each other"));
        }
        if has("verdict_input") && !has("ack") {
            return Err(invalid("verdict_input requires ack"));
        }
        if has("ack") != has("evidence") {
            return Err(invalid("ack and evidence require each other"));
        }
        if (adopt || has("ack")) && !has("issued_generation") {
            return Err(invalid("issued_generation is required"));
        }
        let grant = ctx.workflow_grant();
        let report = grant.with_store(a["destination"].as_str().map(Path::new), |store| {
            self.execute(a, grant, store)
        });
        output(report).map_err(|e| ToolError::Internal(format!("encoding workflow report: {e}")))
    }
}
fn parse<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, WorkflowRefusal> {
    serde_json::from_value(v).map_err(|_| InvalidState.into())
}
impl Mutation {
    fn execute(&self, a: &Value, grant: &WorkflowGrant, store: &Store<'_>) -> Report {
        let s = |k: &str| a[k].as_str();
        let text = |k: &str| s(k).ok_or(InvalidState).map(str::to_owned);
        for p in ["request", "proof", "evidence"].into_iter().filter_map(s) {
            read::check_path(grant, Path::new(p))?;
        }
        let issued = a["issued_generation"].as_u64();
        let req = |session_id, expected_predecessor, op| MutationRequest {
            schema: 1,
            session_id,
            expected_predecessor,
            issued_generation: issued,
            op,
        };
        if self.0 == "start" {
            let storage = s("storage").unwrap_or("private");
            if (storage == "custom") != s("destination").is_some() {
                return Err(UnsafePath.into());
            }
            let control_level = ProjectPolicy::load(grant.project()?)?
                .level(parse(a["control_level"].clone())?, None)?;
            let creation_key = text("creation_key")?;
            let id = session_id(&creation_key)?;
            let op = Operation::Start {
                creation_key,
                control_level,
                track: parse(a["track"].clone())?,
                storage: parse(json!(storage))?,
                destination_id: storage.into(),
            };
            return frontier::start_selected(store, &req(id, None, op), s("request"));
        }
        if self.0 == "move" && s("to") == Some("custom") && s("destination").is_none() {
            return Err(UnsafePath.into());
        }
        let id = text("session")?;
        let v = store.status(&id)?;
        let n = v["generation"].as_u64().ok_or(InvalidState)?;
        let step = s("step").map(str::to_owned);
        let today = chrono::Local::now().date_naive().to_string();
        match self.0 {
            "move" => {
                let op = Operation::Move {
                    storage: parse(a["to"].clone())?,
                    destination_id: text("to")?,
                };
                store.move_session(&req(id, step, op), n)
            }
            "decide" => {
                let path = Path::new(s("proof").ok_or(ApprovalRequired)?);
                let bytes = grant.read(path, 1 << 20, ApprovalRequired)?;
                let digest = s("confirm_digest")
                    .filter(|s| {
                        s.len() == 64
                            && s.bytes()
                                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                    })
                    .ok_or(ApprovalRequired)?;
                if s("actor") != Some("human") {
                    return Err(ApprovalRequired.into());
                }
                let op = Operation::Decide {
                    actor: "human".into(),
                    expected_manifest_sha256: digest.into(),
                    proof_sha256: sha256(&bytes),
                    pending_token: v["pending_token"].as_str().map(str::to_owned),
                };
                frontier::submit_decision(store, &req(id, step, op), n, &bytes, &today)
            }
            "next" if a["adopt_import"] == true => {
                let op = Operation::Adopt {
                    imported_commit_sha256: text("commit_digest")?,
                };
                let req = req(id, v["step_id"].as_str().map(str::to_owned), op);
                store.adopt_import(&req, n, None, None)
            }
            "next" if s("ack").is_some() => {
                if !v["pending_token"].is_null() {
                    return Err(ApprovalRequired.into());
                }
                let path = Path::new(s("evidence").ok_or(InvalidState)?);
                let bytes = grant.read(path, 1 << 20, PrerequisiteMissing)?;
                let verdict_input: Option<VerdictInput> = a
                    .get("verdict_input")
                    .cloned()
                    .map(parse::<VerdictInput>)
                    .transpose()?;
                if let Some(vi) = &verdict_input {
                    vi.validate()?;
                }
                let op = Operation::Next {
                    action: NextAction::Ack,
                    evidence_sha256: Some(sha256(&bytes)),
                    selections: Default::default(),
                    verdict_input,
                };
                let req = req(id, s("ack").map(str::to_owned), op);
                deliver(frontier::next(store, &req, n, Some(&bytes), &today)?)
            }
            "next" if issued.is_none() => deliver(v),
            _ => Err(InvalidState.into()),
        }
    }
}
fn deliver(mut v: Value) -> Report {
    if matches!(
        v["outcome"].as_str(),
        Some("issue-prompt" | "repair-needed")
    ) {
        let p: StepPrompt = parse(v["prompt"].clone())?;
        let intent = Intent {
            source: "workflow next".into(),
            title: p.title,
            body: p.body,
        };
        let BackendOutcome::Inline { intent } =
            InlineBackend.submit(&intent).map_err(|_| InvalidState)?
        else {
            return Err(InvalidState.into());
        };
        v["prompt"]["title"] = intent.title.into();
        v["prompt"]["body"] = intent.body.into();
    }
    Ok(v)
}
