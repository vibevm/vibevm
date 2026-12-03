specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-STATUS-MCP");

use serde::Deserialize;
use serde_json::{Value, json};
use specmark::cell;
use vibe_requirements::process::process_status;

use super::{McpTool, ToolOutput, args::decode_args};
use crate::{ServerContext, ToolDescriptor, ToolError};

/// Read the artifact states and gate observations for one open change.
///
/// ```
/// use vibe_mcp::tools::{McpTool, ProcessStatusMcpTool};
///
/// let descriptor = ProcessStatusMcpTool.descriptor();
/// assert_eq!(descriptor.name, "process_status");
/// assert_eq!(descriptor.input_schema["required"], serde_json::json!(["change"]));
/// ```
#[cell(seam = "McpTool", variant = "process_status")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-STATUS-MCP")]
pub struct ProcessStatusMcpTool;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    change: String,
    #[serde(default)]
    with_gates: bool,
}

impl McpTool for ProcessStatusMcpTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "process_status".into(),
            description: "Read process status for one open change, as in `vibe --json process status`. Declared gates are always included; set with_gates to request the gates array even when no gates are declared.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "change": {"type": "string"},
                    "with_gates": {"type": "boolean", "default": false}
                },
                "required": ["change"],
                "additionalProperties": false
            }),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        let args: Args = decode_args(args)?;
        let report = process_status(&ctx.project_root, &args.change, args.with_gates)
            .map_err(|error| ToolError::Io(std::io::Error::other(error.to_string())))?;
        let structured =
            serde_json::to_value(&report).map_err(|e| ToolError::Internal(e.to_string()))?;
        let pretty = serde_json::to_string_pretty(&report)
            .map_err(|e| ToolError::Internal(e.to_string()))?;
        Ok(ToolOutput::executed(structured, format!("{pretty}\n")))
    }
}
