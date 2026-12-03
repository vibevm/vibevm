//! Render committed output; delivery to the mailbox never advances the frontier.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE");
use super::*;
use serde_json::json;
use vibe_mcp::agentic::{InferenceBackend, Intent, RelayBackend};

pub(super) fn relay(path: &Path, v: &Value) -> anyhow::Result<()> {
    if matches!(
        v["outcome"].as_str(),
        Some("issue-prompt" | "repair-needed")
    ) {
        let prompt: vibe_workflow::prompt::StepPrompt =
            serde_json::from_value(v["prompt"].clone())?;
        RelayBackend::for_project(path).submit(&Intent {
            source: "workflow next".into(),
            title: prompt.title,
            body: prompt.body,
        })?;
    }
    Ok(())
}
pub(super) fn report(ctx: &Context, result: Result<Value>) -> anyhow::Result<Option<u8>> {
    let refused = result.is_err();
    let mut v = result.unwrap_or_else(|e| {
        use vibe_workflow::error::WorkflowRefusalDetails::*;
        let details = match e.details {
            None => Value::Null,
            OutsideWriteArea { paths, .. } => json!({"paths":paths}),
        };
        json!({"ok":false,"code":e.code,"details":details})
    });
    if let Some(digest) = v["effect_manifest_sha256"].as_str() {
        v["digests"] = json!([digest]);
    }
    if ctx.is_json() {
        ctx.emit_json(&v)?;
    } else if !ctx.is_quiet() {
        if let Some(sheet) = v["decision_sheet"].as_str() {
            println!(
                "# Awaiting owner\n\n{sheet}\n\nSubmit the signed decision with `vibe workflow decide`."
            );
        } else if let Some(body) = v["prompt"]["body"].as_str() {
            println!(
                "# {}\n\n{body}\n\nSession: `{}` · generation {}",
                v["prompt"]["title"].as_str().unwrap_or("Workflow"),
                v["session_id"].as_str().unwrap_or_default(),
                v["generation"]
            );
        } else {
            println!(
                "# Workflow {}\n\n```json\n{}\n```",
                if refused { "refusal" } else { "report" },
                serde_json::to_string_pretty(&v)?
            );
        }
    }
    Ok(refused.then_some(1))
}
