//! MCP `units_query` — the read-only units answer over MCP (PROP-078 ##UNITS-QUERY-SURFACES):
//! the same vibe-units-report/1 document `vibe units --json` prints, from the
//! same `vibe_requirements::units::units_query` call.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");

use serde::Deserialize;
use serde_json::{Value, json};
use specmark::{cell, spec};
use vibe_requirements::QueryError;
use vibe_requirements::units::{
    UNITS_LIMIT_MAX, UNITS_LIMIT_MIN, UnitKind, UnitSpace, UnitsContext, UnitsQuery,
    UnitsQueryError, text, units_query,
};
use vibe_workspace::Workspace;

use super::{McpTool, ToolOutput};
use crate::{ServerContext, ToolDescriptor, ToolError};

/// MCP `units_query`: list the kinded units of this project and of the
/// packages its lock selects — the same document the CLI's
/// `vibe units --json` prints, because both call
/// `vibe_requirements::units::units_query`.
///
/// ```
/// use vibe_mcp::tools::{McpTool, UnitsQueryMcpTool};
///
/// let descriptor = UnitsQueryMcpTool.descriptor();
/// assert_eq!(descriptor.name, "units_query");
/// assert!(descriptor.input_schema["required"].is_null());
/// let properties = descriptor.input_schema["properties"].as_object().unwrap();
/// assert_eq!(properties.len(), 5);
/// assert!(properties.get("path").is_none());
/// assert_eq!(descriptor.input_schema["properties"]["limit"]["default"], 100);
/// assert_eq!(descriptor.input_schema["properties"]["limit"]["maximum"], 256);
/// ```
#[cell(seam = "McpTool", variant = "units_query")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")]
pub struct UnitsQueryMcpTool;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitsQueryArgs {
    #[serde(default)]
    address_prefix: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    space: Option<String>,
    #[serde(default)]
    key: Option<String>,
    #[serde(default = "default_limit")]
    limit: u32,
}

fn default_limit() -> u32 {
    UnitsQuery::default().limit()
}

impl McpTool for UnitsQueryMcpTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "units_query".into(),
            description: "List the units that have a kind (req, scenario, principle, prop, design, guide) in this project and in the packages its lock selects: address, kind, key, label, parent, space (baseline, change, closed), digest and relations with their state. Returns the vibe-units-report/1 document as structuredContent (identical to the CLI's `vibe units --json`) plus its text form. Ask space=baseline for what is in force now. All arguments are optional; there is deliberately no `path`: the project is fixed when this MCP server starts. Read-only and algorithmic: nothing is synced, written, installed or sent anywhere, and no model is called.".into(),
            input_schema: json!({"type":"object", "properties":{
                "address_prefix":{"type":"string","description":"Keep addresses that start with this spec:// prefix."},
                "kind":{"type":"string","enum":UnitKind::ALL.iter().map(|k| k.as_str()).collect::<Vec<_>>(),"description":"Keep units of this kind."},
                "space":{"type":"string","enum":UnitSpace::ALL.iter().map(|s| s.as_str()).collect::<Vec<_>>(),"description":"Keep units in this space."},
                "key":{"type":"string","description":"Keep units whose key equals this text exactly."},
                "limit":{"type":"integer","minimum":UNITS_LIMIT_MIN,"maximum":UNITS_LIMIT_MAX,"default":default_limit(),"description":"Return at most this many units."}
            },"additionalProperties":false}),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        let query = parse_query(args)?;
        let selected = Workspace::discover_selected(&ctx.project_root).ok();
        let context = UnitsContext {
            selected_root: selected
                .as_ref()
                .map_or_else(|| ctx.project_root.clone(), |s| s.selected_root.clone()),
            observed_at: chrono::Utc::now(),
            materialized_format: selected.as_ref().map(|s| {
                vibe_orchestrator::resolve_spec_format(
                    &s.workspace.root_manifest,
                    ctx.lifecycle_policy.spec_format_default,
                )
            }),
        };
        let report = units_query(&query, &context).map_err(refuse)?;
        let structured = serde_json::to_value(&report).map_err(|error| {
            ToolError::Internal(format!("serialising the units report: {error}"))
        })?;
        Ok(ToolOutput::executed(structured, text::render(&report)))
    }
}

fn parse_query(args: &Value) -> Result<UnitsQuery, ToolError> {
    let normalized = match args {
        Value::Null => json!({}),
        Value::Object(_) => args.clone(),
        other => {
            return Err(ToolError::InvalidArguments(format!(
                "`units_query` takes an object with the optional members `address_prefix`, `kind`, `space`, `key` and `limit` — got {other}"
            )));
        }
    };
    let decoded:UnitsQueryArgs=serde_json::from_value(normalized).map_err(|error|ToolError::InvalidArguments(format!("`units_query` takes only the optional members `address_prefix`, `kind`, `space`, `key` and `limit`; there is deliberately no `path`: {error}")))?;
    UnitsQuery::try_new(
        decoded.address_prefix.as_deref(),
        decoded.kind.as_deref(),
        decoded.space.as_deref(),
        decoded.key.as_deref(),
        decoded.limit,
    )
    .map_err(|error| ToolError::InvalidArguments(typed_chain(&error)))
}

fn refuse(error: UnitsQueryError) -> ToolError {
    let text = typed_chain(&error);
    match error {
        UnitsQueryError::InvalidQuery { .. } => ToolError::InvalidArguments(text),
        UnitsQueryError::Query(QueryError::Invariant(_) | QueryError::Wire { .. }) => {
            ToolError::Internal(text)
        }
        UnitsQueryError::Query(_) => ToolError::Io(std::io::Error::other(text)),
    }
}

fn typed_chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    text
}
