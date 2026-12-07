//! Registration and argument boundary for workspace-bound workflow calls.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");
mod mutate;
mod read;
use super::{McpTool, ToolOutput};
use crate::{ServerContext, ToolDescriptor, ToolError, workflow_grant::output};
use serde_json::{Value, json};
use std::path::Path;
use vibe_workflow::error::{WorkflowErrorCode::UnsafePath, WorkflowRefusal};

type Report = Result<Value, WorkflowRefusal>;

#[derive(Clone, Copy)]
enum ReadTool {
    Status,
    Diagnose,
    Slop,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
pub(super) fn register(tools: &mut Vec<Box<dyn McpTool>>) {
    use mutate::Mutation;
    for tool in [
        Mutation(
            "start",
            "track creation_key",
            "control_level storage destination request",
        ),
        Mutation(
            "next",
            "session",
            "ack issued_generation evidence verdict_input adopt_import commit_digest destination",
        ),
        Mutation(
            "decide",
            "session step issued_generation",
            "actor confirm_digest proof",
        ),
        Mutation("move", "session to step issued_generation", "destination"),
    ] {
        tools.push(Box::new(tool));
    }
    for tool in [ReadTool::Status, ReadTool::Diagnose, ReadTool::Slop] {
        tools.push(Box::new(tool));
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
impl McpTool for ReadTool {
    fn descriptor(&self) -> ToolDescriptor {
        let string = json!({"type":"string"});
        let (name, description, properties, required) = match self {
            Self::Status => (
                "workflow_status",
                "Read a committed workflow session without advancing it.",
                json!({"session":string,"destination":string}),
                json!(["session"]),
            ),
            Self::Diagnose => (
                "workflow_diagnose",
                "Inspect workspace evidence without starting a session.",
                json!({"domain":string}),
                json!([]),
            ),
            Self::Slop => (
                "workflow_slop",
                "Compare workflow telemetry without changing the workspace.",
                json!({"auto_control":{"type":"string","enum":["advisory","enforce-ratchet"]},"baseline":string,"scope":string}),
                json!([]),
            ),
        };
        ToolDescriptor {
            name: name.into(),
            description: description.into(),
            input_schema: json!({"type":"object","properties":properties,"required":required,"additionalProperties":false}),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        let grant = ctx.workflow_grant();
        let escape = ["path", "project_root"]
            .iter()
            .filter_map(|k| args.get(k)?.as_str())
            .any(|s| read::check_path(grant, Path::new(s)).is_err());
        let report = if escape {
            Err(UnsafePath.into())
        } else {
            read::run(*self, args, grant)?
        };
        output(report).map_err(|e| ToolError::Internal(format!("encoding workflow report: {e}")))
    }
}
