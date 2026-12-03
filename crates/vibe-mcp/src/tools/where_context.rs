specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-MCP-TOOL");

use serde_json::{Value, json};
use specmark::{cell, spec};
use vibe_trace::providers::HostCodePositions;
use vibe_workspace::where_ctx::{DEFAULT_LIMIT, inspect};

use super::{McpTool, ToolOutput, args::decode_args};
use crate::{ServerContext, ToolDescriptor, ToolError};

/// Locate the editable source of a phrase or a `file:line` position.
///
/// ```
/// use vibe_mcp::tools::{McpTool, WhereContextMcpTool};
/// assert_eq!(WhereContextMcpTool.descriptor().name, "where_context");
/// ```
#[cell(seam = "McpTool", variant = "where_context")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-MCP-TOOL")]
pub struct WhereContextMcpTool;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Arguments {
    query: String,
    #[serde(default = "default_limit")]
    limit: u16,
}

fn default_limit() -> u16 {
    DEFAULT_LIMIT
}

const MAX_LIMIT: u16 = 256;

impl McpTool for WhereContextMcpTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "where_context".into(),
            description: "Locate the editable source of a phrase or file:line in this project."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT, "default": DEFAULT_LIMIT}
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        let Arguments { query, limit } = decode_args(args)?;
        if !(1..=MAX_LIMIT).contains(&limit) {
            return Err(ToolError::InvalidArguments(format!(
                "limit must be between 1 and {MAX_LIMIT}"
            )));
        }
        let report = inspect(&ctx.project_root, &query, limit, &HostCodePositions)
            .map_err(|e| ToolError::Internal(format!("inspecting where context: {e}")))?;
        let value = serde_json::to_value(report)
            .map_err(|e| ToolError::Internal(format!("serializing where report: {e}")))?;
        Ok(ToolOutput::ok(value))
    }
}
