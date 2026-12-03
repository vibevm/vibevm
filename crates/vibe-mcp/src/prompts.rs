//! Native MCP prompts retrieve a committed instruction; they never issue one.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-NATIVE-PROMPTS");

use crate::{JsonRpcError, JsonRpcRequest, JsonRpcResponse, ServerContext};
use serde_json::{Value, json};
use specmark::spec;

const NAME: &str = "workflow_step";

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-NATIVE-PROMPTS")]
pub(super) fn list(req: JsonRpcRequest) -> JsonRpcResponse {
    JsonRpcResponse::ok(
        req.id,
        json!({"prompts":[{
            "name":NAME,"description":"Read the currently issued workflow step.",
            "arguments":[{"name":"session_id","required":true},{"name":"step_id","required":true}]
        }]}),
    )
}

fn not_found() -> JsonRpcError {
    JsonRpcError {
        code: -32000,
        message: "Workflow prompt not found".into(),
        data: Some(json!({"code":"WF-PROMPT-NOT-FOUND"})),
    }
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-NATIVE-PROMPTS")]
pub(super) fn get(req: JsonRpcRequest, ctx: &ServerContext) -> JsonRpcResponse {
    match lookup(req.params.as_ref().unwrap_or(&Value::Null), ctx) {
        Ok(result) => JsonRpcResponse::ok(req.id, result),
        Err(error) => JsonRpcResponse::error(req.id, error),
    }
}

fn lookup(params: &Value, ctx: &ServerContext) -> Result<Value, JsonRpcError> {
    let name = params["name"]
        .as_str()
        .ok_or_else(|| JsonRpcError::invalid_params("missing string name"))?;
    if name != NAME {
        return Err(not_found());
    }
    let args = &params["arguments"];
    let (Some(session), Some(step), Some(2)) = (
        args["session_id"].as_str(),
        args["step_id"].as_str(),
        args.as_object().map(|a| a.len()),
    ) else {
        return Err(JsonRpcError::invalid_params(
            "workflow_step requires string session_id and step_id",
        ));
    };
    let view = ctx
        .workflow_grant()
        .with_store(None, |store| store.status(session))
        .map_err(|_| not_found())?;
    let prompt = &view["prompt"];
    if !matches!(
        view["outcome"].as_str(),
        Some("issue-prompt" | "repair-needed")
    ) || view["session_id"] != session
        || view["step_id"] != step
        || prompt["session_id"] != session
        || prompt["step_id"] != step
    {
        return Err(not_found());
    }
    let encoded = vibe_workflow::envelope::encode(Ok(prompt.clone()), |_| {})
        .map_err(|_| JsonRpcError::internal("could not encode workflow prompt"))?;
    Ok(
        json!({"description":prompt["title"],"messages":[{"role":"user","content":{"type":"text","text":encoded.text}}]}),
    )
}
