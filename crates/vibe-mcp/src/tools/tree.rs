specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools");

use super::{McpTool, ToolOutput};
use crate::{ServerContext, ToolDescriptor, ToolError};
use serde_json::{Value, json};
use specmark::{cell, spec};
use vibe_core::{manifest::Manifest, user_config::UserConfig};

/// Read the package tree for the project selected by the server.
///
/// ```
/// use vibe_mcp::tools::McpTool;
/// assert_eq!(vibe_mcp::tools::TreeMcpTool.descriptor().name, "tree");
/// ```
#[cell(seam = "McpTool", variant = "tree")]
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools")]
pub struct TreeMcpTool;

impl McpTool for TreeMcpTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "tree".into(),
            description: "The project's package tree — the same document `vibe tree --json` prints (package-tree schema v1) without the CLI `ok`/`command` keys: every locked package with its effective boot load type, the flags that explain it, its source and provenance, plus the boot lanes, in-place specs and diagnostics. Read-only; takes no arguments.".into(),
            input_schema: json!({"type":"object", "properties":{}, "additionalProperties":false}),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        match args {
            Value::Null => {}
            Value::Object(map) if map.is_empty() => {}
            Value::Object(map) => {
                let keys: Vec<_> = map.keys().map(String::as_str).collect();
                return Err(ToolError::InvalidArguments(format!(
                    "`tree` takes no arguments; unexpected: {}",
                    keys.join(", ")
                )));
            }
            _ => {
                return Err(ToolError::InvalidArguments(
                    "`tree` takes no arguments; pass {} or omit arguments".into(),
                ));
            }
        }
        let manifest = Manifest::read(ctx.project_root.join(Manifest::FILENAME))
            .map_err(|e| ToolError::Internal(format!("reading vibe.toml: {e}")))?;
        let user = UserConfig::load()
            .map_err(|e| ToolError::Internal(format!("loading the user config: {e}")))?;
        let format = vibe_orchestrator::resolve_spec_format(&manifest, user.install.spec_format);
        let tree = vibe_workspace::tree::build_tree_bound(&ctx.project_root, format)
            .map_err(|e| ToolError::Internal(format!("building the package tree: {e:#}")))?;
        let value = serde_json::to_value(&tree)
            .map_err(|e| ToolError::Internal(format!("serialising the package tree: {e}")))?;
        Ok(ToolOutput::ok(value))
    }
}
