specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools");

use serde_json::{Value, json};
use specmark::{cell, spec};
use vibe_workspace::spec_section::{self, ReadOptions};

use super::{McpTool, ToolOutput};
use crate::{ServerContext, ToolDescriptor, ToolError};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadSpecArgs {
    address: String,
    #[serde(default)]
    expand_embeds: bool,
}

/// Fetch a spec section and the origin of its text.
///
/// ```
/// use vibe_mcp::tools::{McpTool, ReadSpecMcpTool};
/// let descriptor = ReadSpecMcpTool.descriptor();
/// assert_eq!(descriptor.name, "read_spec");
/// assert_eq!(descriptor.input_schema["required"][0], "address");
/// ```
#[cell(seam = "McpTool", variant = "read_spec")]
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools")]
pub struct ReadSpecMcpTool;

impl McpTool for ReadSpecMcpTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "read_spec".into(),
            description: "Read one spec section by its `spec://<group>/<name>[@<version>]/<document>[#anchor]` address from the version this project's vibe.lock selects (the project's own tree for its own coordinate). Returns package, version, file, format, disposition (authored/converted/copied), sha256 and text: the same object `vibe show section --json` prints. A refusal carries `kind`: invalid-address, not-installed, version-mismatch, doc-not-found, anchor-not-found, outside-package or unreadable-source. Read-only.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "address": {
                        "type": "string",
                        "description": "`spec://<group>/<name>[@<version>]/<document>[#anchor]`; without #anchor the whole document is returned."
                    },
                    "expand_embeds": {
                        "type": "boolean",
                        "description": "Expand `#embed` directives in the returned text. Default: false."
                    }
                },
                "required": ["address"],
                "additionalProperties": false
            }),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        let args: ReadSpecArgs = serde_json::from_value(args.clone())
            .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
        let options = ReadOptions {
            expand_embeds: args.expand_embeds,
        };
        match spec_section::read(&ctx.project_root, &args.address, options) {
            Ok(read) => serde_json::to_value(&read)
                .map(ToolOutput::ok)
                .map_err(|e| ToolError::Internal(format!("serialising read_spec report: {e}"))),
            Err(refusal) => Ok(ToolOutput::executed_failure(
                json!({
                    "ok": false, "kind": refusal.kind.as_str(), "error": refusal.message
                }),
                refusal.message,
            )),
        }
    }
}
