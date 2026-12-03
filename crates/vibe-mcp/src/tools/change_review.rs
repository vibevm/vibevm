specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-MCP");

use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use specmark::{cell, spec};
use vibe_requirements::change::review::{render_markdown, review_change};
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::Workspace;

use super::{McpTool, ToolOutput};
use crate::{ServerContext, ToolDescriptor, ToolError};

/// Review one change in the server's project, optionally against a Git revision.
///
/// ```
/// use vibe_mcp::tools::{ChangeReviewMcpTool, McpTool};
/// let descriptor = ChangeReviewMcpTool.descriptor();
/// assert_eq!(descriptor.name, "change_review");
/// assert_eq!(descriptor.input_schema["properties"]["format"]["enum"],
///            serde_json::json!(["json", "markdown"]));
/// ```
#[cell(seam = "McpTool", variant = "change_review")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-MCP")]
pub struct ChangeReviewMcpTool;

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    #[default]
    Json,
    Markdown,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Arguments {
    id: String,
    #[serde(default, deserialize_with = "present_ref")]
    against: Option<String>,
    #[serde(default)]
    with_coverage: bool,
    #[serde(default)]
    format: Format,
}

// Omission selects the working tree; an explicit null must not select it.
fn present_ref<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

fn invalid(error: impl std::fmt::Display) -> ToolError {
    ToolError::InvalidArguments(error.to_string())
}

impl McpTool for ChangeReviewMcpTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "change_review".into(),
            description: "Review one change in the server project. Return the CLI's vibe-change-review/1 report as JSON (default), or its Markdown pull-request view as text.".into(),
            input_schema: json!({"type":"object", "required":["id"], "additionalProperties":false,
                "properties":{
                    "id":{"type":"string","minLength":1},
                    "against":{"type":"string","minLength":1},
                    "with_coverage":{"type":"boolean"},
                    "format":{"type":"string","enum":["json","markdown"]}
                }
            }),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        if !args.is_object() {
            return Err(invalid("`change_review` takes an object"));
        }
        let args = Arguments::deserialize(args).map_err(invalid)?;
        let name = match args.id.split_once(':') {
            Some((mount, name)) => {
                vibe_core::manifest::check_mount_name(mount).map_err(invalid)?;
                name
            }
            None => &args.id,
        };
        if name.chars().any(char::is_whitespace)
            || vibe_safefs::ensure_safe_component(name).is_err()
        {
            return Err(invalid(
                "`id` must name one change, optionally qualified by its mount",
            ));
        }
        if args.against.as_ref().is_some_and(|s| s.trim().is_empty()) {
            return Err(invalid("`against` must be a nonempty Git reference"));
        }
        let selected = Workspace::discover_selected(&ctx.project_root)
            .map_err(|e| ToolError::Io(std::io::Error::other(e.to_string())))?;
        let report = review_change(
            &selected,
            &args.id,
            args.against.as_deref(),
            args.with_coverage,
            &chrono::Utc::now().date_naive().to_string(),
            &HostTraceCoverage,
        )
        .map_err(invalid)?;
        match args.format {
            Format::Json => Ok(ToolOutput::ok(
                serde_json::to_value(report).map_err(|e| ToolError::Internal(e.to_string()))?,
            )),
            Format::Markdown => Ok(ToolOutput::success_text(render_markdown(&report))),
        }
    }
}
