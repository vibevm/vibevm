specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools");

use super::{
    McpTool, ServerContext, ToolDescriptor, ToolError, ToolOutput, machine_json_path, parse_pkgref,
};
use serde_json::{Value, json};
use specmark::{cell, spec};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryPackageArgs {
    name: String,
}

/// Look up an installed package in the lockfile and return its full
/// entry. Read-only.
///
/// ```
/// use vibe_mcp::tools::{McpTool, QueryPackageMcpTool};
/// assert_eq!(QueryPackageMcpTool.descriptor().name, "query_package");
/// ```
#[cell(seam = "McpTool", variant = "query_package")]
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools")]
pub struct QueryPackageMcpTool;

impl McpTool for QueryPackageMcpTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "query_package".to_string(),
            description:
                "Look up an installed package in the project's lockfile and return its full lockfile entry: kind, name, version, content_hash, registry, source_url, source_ref, resolved_commit, files_written, features, subskills_active, describes (PURL), language. Use this when the agent needs precise version/identity information about something the project already depends on. The response is JSON; the `content_hash` field is the canonical identity per PROP-002 §2.1."
                    .to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Group-qualified package reference in `<group>/<name>` form (e.g. `org.vibevm/wal`)."
                    }
                },
                "required": ["name"],
                "additionalProperties": false
            }),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        let QueryPackageArgs { name } = crate::tools::args::decode_args(args)?;
        let name = name.as_str();
        let (group, pname) = parse_pkgref(name)?;
        let lockfile = ctx
            .load_lockfile()
            .map_err(|e| ToolError::Internal(format!("loading lockfile: {e}")))?;
        let entry = lockfile
            .find(&group, &pname)
            .ok_or_else(|| ToolError::NotFound(format!("package `{name}` not in lockfile")))?;

        let subskills: Vec<Value> = entry
            .subskills_active
            .iter()
            .map(|s| {
                let mut obj = serde_json::Map::new();
                obj.insert("path".into(), Value::String(s.path.clone()));
                obj.insert("delivery".into(), Value::String(s.delivery.clone()));
                if let Some(d) = &s.describes {
                    obj.insert("describes".into(), Value::String(d.clone()));
                }
                Value::Object(obj)
            })
            .collect();
        let files: Vec<Value> = entry
            .files_written
            .iter()
            .map(|path| Value::String(machine_json_path(path)))
            .collect();

        Ok(ToolOutput::ok(json!({
            "kind": entry.kind.as_str(),
            "name": entry.name,
            "version": entry.version.to_string(),
            "registry": entry.registry,
            "source_url": entry.source_url,
            "source_ref": entry.source_ref,
            "resolved_commit": entry.resolved_commit,
            "content_hash": entry.content_hash,
            "boot_snippet": entry.boot_snippet,
            "files_written": files,
            "features": entry.features,
            "subskills_active": subskills,
            "describes": entry.describes,
            "language": entry.language,
        })))
    }
}
