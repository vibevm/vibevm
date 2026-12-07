//! Render committed output; delivery to the mailbox never advances the frontier.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE");
use super::*;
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
    let envelope = vibe_workflow::envelope::encode(result, |v| ctx.stamp_workflow(v))?;
    let refused = envelope.refused;
    let v = envelope.value;
    if ctx.is_json() {
        ctx.emit_workflow(v, &envelope.text)?;
    } else if !ctx.is_quiet() {
        if v["domain_count"].is_number() {
            println!(
                "Domains: {}{}",
                v["domain_count"],
                if v["truncated"] == true {
                    " (summary truncated)"
                } else {
                    ""
                }
            );
            for row in v["domains"].as_array().into_iter().flatten() {
                println!(
                    "{}: coverage {} · active changes {} ({}) · import candidates {} · blockers {} {}",
                    row["domain"].as_str().unwrap_or("?"),
                    row["coverage"].as_str().unwrap_or("unknown"),
                    row["active_changes"],
                    row["active_change_count"],
                    row["import_candidates_count"],
                    row["blocker_count"],
                    row["top_blockers"]
                );
            }
            println!("Next: vibe workflow list");
        } else if let Some(sheet) = v["decision_sheet"].as_str() {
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
