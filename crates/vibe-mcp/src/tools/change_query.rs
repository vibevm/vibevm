specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-MCP-QUERY");

use serde::Deserialize;
use serde_json::{Value, json};
use specmark::{cell, spec};
use vibe_requirements::change::{check_changes, list_changes, show_change};
use vibe_workspace::Workspace;

use super::{McpTool, ToolOutput};
use crate::{ServerContext, ToolDescriptor, ToolError};

/// Read authored changes for the server's selected workspace node.
///
/// ```
/// use vibe_mcp::tools::{ChangeQueryMcpTool, McpTool};
///
/// let descriptor = ChangeQueryMcpTool.descriptor();
/// assert_eq!(descriptor.name, "change_query");
/// assert_eq!(descriptor.input_schema["required"], serde_json::json!(["mode"]));
/// ```
#[cell(seam = "McpTool", variant = "change_query")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-MCP-QUERY")]
pub struct ChangeQueryMcpTool;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeQueryArgs {
    mode: String,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    ids: Vec<String>,
}

enum Query {
    List,
    Show(String),
    Check(Vec<String>),
}

impl Query {
    fn parse(args: &Value) -> Result<Self, ToolError> {
        let normalized = match args {
            Value::Null => json!({}),
            Value::Object(_) => args.clone(),
            _ => {
                return Err(ToolError::InvalidArguments(
                    "`change_query` takes an object".into(),
                ));
            }
        };
        let args: ChangeQueryArgs = serde_json::from_value(normalized).map_err(|error| ToolError::InvalidArguments(format!("`change_query` takes `mode` (list|show|check), `id` for show and `ids` for check, nothing else: {error}")))?;
        match (args.mode.as_str(), args.id) {
            ("list", None) if args.ids.is_empty() => Ok(Self::List),
            ("show", Some(id)) if args.ids.is_empty() => Ok(Self::Show(id)),
            ("check", None) => Ok(Self::Check(args.ids)),
            _ => Err(ToolError::InvalidArguments("`change_query` expects list with no filters, show with one `id`, or check with optional `ids`".into())),
        }
    }
}

fn io_error(error: impl std::fmt::Display) -> ToolError {
    ToolError::Io(std::io::Error::other(error.to_string()))
}

impl McpTool for ChangeQueryMcpTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "change_query".into(),
            description: "Read authored changes of this project (PROP-071), read-only: mode list names every change, show returns one change's digests, documents, work items and origin drift, check returns whether each change still matches the installed origin bytes. structuredContent is exactly the vibe-change-list/1, vibe-change-report/1 or vibe-change-check/1 document that `vibe change ... --json` prints; for a change that a dialect recipe found, show returns the vibe-dialect-change-report/1 document.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "mode": {"type": "string", "enum": ["list", "show", "check"]},
                    "id": {"type": "string"},
                    "ids": {"type": "array", "items": {"type": "string"}}
                },
                "required": ["mode"],
                "additionalProperties": false
            }),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        let query = Query::parse(args)?;
        let selected = Workspace::discover_selected(&ctx.project_root).map_err(io_error)?;
        let result = match query {
            Query::List => serde_json::to_value(list_changes(&selected).map_err(io_error)?),
            Query::Show(id) => serde_json::to_value(
                show_change(&selected, &id)
                    .map_err(|error| ToolError::NotFound(error.to_string()))?,
            ),
            Query::Check(ids) => {
                serde_json::to_value(check_changes(&selected, &ids).map_err(io_error)?)
            }
        };
        Ok(ToolOutput::ok(
            result.map_err(|error| ToolError::Internal(error.to_string()))?,
        ))
    }
}
