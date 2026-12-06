//! MCP tool-behaviour hints (`ToolAnnotations`) emitted under `"annotations"`
//! in `tools/list` responses while preserving `PROTOCOL_VERSION = "2024-11-05"`.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools");

use serde::{Deserialize, Serialize};
use specmark::spec;

/// Standard MCP tool-behaviour hints attached to each `tools/list` entry.
///
/// ```
/// use vibe_mcp::ToolAnnotations;
///
/// let ann = ToolAnnotations::read_only("Query Package");
/// let json = serde_json::to_value(&ann).unwrap();
/// assert_eq!(json["title"], "Query Package");
/// assert_eq!(json["readOnlyHint"], true);
/// assert_eq!(json["destructiveHint"], false);
/// assert_eq!(json["idempotentHint"], true);
/// assert_eq!(json["openWorldHint"], false);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools")]
pub struct ToolAnnotations {
    /// Human-readable title for the tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// True when the tool does not modify its environment.
    pub read_only_hint: bool,
    /// True when the tool may perform destructive updates to its environment.
    pub destructive_hint: bool,
    /// True when calling the tool repeatedly with the same arguments has no additional effect.
    pub idempotent_hint: bool,
    /// True when the tool may interact with external entities outside the local workspace.
    pub open_world_hint: bool,
}

impl ToolAnnotations {
    /// Construct annotations for a local, idempotent, read-only tool.
    ///
    /// ```
    /// use vibe_mcp::ToolAnnotations;
    ///
    /// let ann = ToolAnnotations::read_only("Inspect Package Tree");
    /// assert!(ann.read_only_hint);
    /// assert!(!ann.destructive_hint);
    /// assert!(ann.idempotent_hint);
    /// assert!(!ann.open_world_hint);
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools")]
    pub fn read_only(title: impl Into<String>) -> Self {
        Self {
            title: Some(title.into()),
            read_only_hint: true,
            destructive_hint: false,
            idempotent_hint: true,
            open_world_hint: false,
        }
    }

    /// Construct annotations for a non-destructive mutating tool.
    ///
    /// ```
    /// use vibe_mcp::ToolAnnotations;
    ///
    /// let ann = ToolAnnotations::mutating("Advance Workflow Session", false, false);
    /// assert!(!ann.read_only_hint);
    /// assert!(!ann.destructive_hint);
    /// assert!(!ann.idempotent_hint);
    /// assert!(!ann.open_world_hint);
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools")]
    pub fn mutating(
        title: impl Into<String>,
        idempotent_hint: bool,
        open_world_hint: bool,
    ) -> Self {
        Self {
            title: Some(title.into()),
            read_only_hint: false,
            destructive_hint: false,
            idempotent_hint,
            open_world_hint,
        }
    }

    /// Construct annotations for a mutating tool that may overwrite or relocate state.
    ///
    /// ```
    /// use vibe_mcp::ToolAnnotations;
    ///
    /// let ann = ToolAnnotations::destructive("Run Lifecycle Phase", false, true);
    /// assert!(!ann.read_only_hint);
    /// assert!(ann.destructive_hint);
    /// assert!(!ann.idempotent_hint);
    /// assert!(ann.open_world_hint);
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools")]
    pub fn destructive(
        title: impl Into<String>,
        idempotent_hint: bool,
        open_world_hint: bool,
    ) -> Self {
        Self {
            title: Some(title.into()),
            read_only_hint: false,
            destructive_hint: true,
            idempotent_hint,
            open_world_hint,
        }
    }
}

/// Look up the canonical [`ToolAnnotations`] for a built-in MCP tool by name.
///
/// ```
/// use vibe_mcp::tools::annotations::builtin_annotations;
///
/// let ann = builtin_annotations("query_package").unwrap();
/// assert!(ann.read_only_hint);
/// assert!(builtin_annotations("unknown_custom_tool").is_none());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools")]
pub fn builtin_annotations(tool_name: &str) -> Option<ToolAnnotations> {
    let ann = match tool_name {
        // Read-only query / inspect / preview / plan tools (24)
        "plan_manifest_migration" => ToolAnnotations::read_only("Plan Manifest Migration"),
        "query_package" => ToolAnnotations::read_only("Query Package"),
        "configuration_preview" => ToolAnnotations::read_only("Preview Package Configuration"),
        "configuration_preview_v2" => {
            ToolAnnotations::read_only("Preview Package Configuration (v2)")
        }
        "read_subskill" => ToolAnnotations::read_only("Read Subskill"),
        "agentic_explain" => ToolAnnotations::read_only("Agentic Explain"),
        "explain" => ToolAnnotations::read_only("Explain Spec Traceability"),
        "query" => ToolAnnotations::read_only("Query Spec Map"),
        "select" => ToolAnnotations::read_only("Select Spec Map Subgraph"),
        "where_context" => ToolAnnotations::read_only("Locate Context Source"),
        "list_tools" => ToolAnnotations::read_only("List Project Tools"),
        "tree" => ToolAnnotations::read_only("Inspect Package Tree"),
        "lifecycle_tasks" => ToolAnnotations::read_only("Inspect Lifecycle Tasks"),
        "requirements_query" => ToolAnnotations::read_only("Query Requirements"),
        "units_query" => ToolAnnotations::read_only("Query Spec Units"),
        "change_query" => ToolAnnotations::read_only("Query Changes"),
        "change_review" => ToolAnnotations::read_only("Review Change"),
        "coverage_query" => ToolAnnotations::read_only("Query Coverage"),
        "process_status" => ToolAnnotations::read_only("Inspect Process Status"),
        "read_doc" => ToolAnnotations::read_only("Read Documentation Page"),
        "read_spec" => ToolAnnotations::read_only("Read Spec Section"),
        "workflow_status" => ToolAnnotations::read_only("Inspect Workflow Status"),
        "workflow_diagnose" => ToolAnnotations::read_only("Diagnose Workflow Workspace"),
        "workflow_slop" => ToolAnnotations::read_only("Inspect Workflow Slop Telemetry"),

        // Mutating / destructive tools (7)
        "manifest_migration_operation" => {
            ToolAnnotations::destructive("Run Manifest Migration Operation", false, false)
        }
        "materialise_subskill" => ToolAnnotations::destructive("Materialise Subskill", true, false),
        "lifecycle_run" => ToolAnnotations::destructive("Run Lifecycle Phase", false, true),
        "workflow_start" => ToolAnnotations::mutating("Start Workflow Session", true, false),
        "workflow_next" => ToolAnnotations::mutating("Advance Workflow Session", false, false),
        "workflow_decide" => ToolAnnotations::mutating("Record Workflow Decision", false, false),
        "workflow_move" => ToolAnnotations::destructive("Move Workflow Session", false, false),

        _ => return None,
    };
    Some(ann)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{Value, json};

    use super::*;
    use crate::{PROTOCOL_VERSION, ServerContext, default_tools, dispatch_one};

    const EXPECTED_MUTATING: &[&str] = &[
        "lifecycle_run",
        "manifest_migration_operation",
        "materialise_subskill",
        "workflow_decide",
        "workflow_move",
        "workflow_next",
        "workflow_start",
    ];

    const EXPECTED_READ_ONLY: &[&str] = &[
        "agentic_explain",
        "change_query",
        "change_review",
        "configuration_preview",
        "configuration_preview_v2",
        "coverage_query",
        "explain",
        "lifecycle_tasks",
        "list_tools",
        "plan_manifest_migration",
        "process_status",
        "query",
        "query_package",
        "read_doc",
        "read_spec",
        "read_subskill",
        "requirements_query",
        "select",
        "tree",
        "units_query",
        "where_context",
        "workflow_diagnose",
        "workflow_slop",
        "workflow_status",
    ];

    #[test]
    fn every_default_tool_carries_non_empty_annotations() {
        let tools = default_tools();
        assert_eq!(
            tools.len(),
            EXPECTED_READ_ONLY.len() + EXPECTED_MUTATING.len(),
            "built-in tool count drifted; update annotations and split expectations"
        );
        for tool in &tools {
            let name = tool.descriptor().name;
            let ann = tool
                .annotations()
                .unwrap_or_else(|| panic!("tool `{name}` is missing ToolAnnotations"));
            assert!(
                ann.title.as_deref().is_some_and(|t| !t.trim().is_empty()),
                "tool `{name}` must have a non-empty annotation title"
            );
        }
    }

    #[test]
    fn read_only_and_mutating_split_matches_every_builtin_tool() {
        let mut actual_read_only = BTreeSet::new();
        let mut actual_mutating = BTreeSet::new();
        for tool in default_tools() {
            let name = tool.descriptor().name;
            let ann = tool.annotations().expect("builtin annotations");
            if ann.read_only_hint {
                assert!(
                    !ann.destructive_hint && ann.idempotent_hint && !ann.open_world_hint,
                    "read-only tool `{name}` carried unexpected mutation/open-world hints: {ann:?}"
                );
                actual_read_only.insert(name);
            } else {
                actual_mutating.insert(name);
            }
        }
        let expected_ro: BTreeSet<String> =
            EXPECTED_READ_ONLY.iter().map(|s| (*s).to_owned()).collect();
        let expected_mut: BTreeSet<String> =
            EXPECTED_MUTATING.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(actual_read_only, expected_ro);
        assert_eq!(actual_mutating, expected_mut);

        // Verify accurate mutating flags on key destructive / open-world tools.
        let lifecycle = builtin_annotations("lifecycle_run").unwrap();
        assert!(
            !lifecycle.read_only_hint && lifecycle.destructive_hint && lifecycle.open_world_hint
        );
        let decide = builtin_annotations("workflow_decide").unwrap();
        assert!(!decide.read_only_hint && !decide.destructive_hint && !decide.idempotent_hint);
        let start = builtin_annotations("workflow_start").unwrap();
        assert!(!start.read_only_hint && !start.destructive_hint && start.idempotent_hint);
        let mv = builtin_annotations("workflow_move").unwrap();
        assert!(!mv.read_only_hint && mv.destructive_hint && !mv.idempotent_hint);
    }

    #[test]
    fn tools_list_wire_response_emits_annotations_on_every_tool() {
        let dir = tempfile::tempdir().unwrap();
        let req = json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/list",
            "params": {}
        })
        .to_string();
        let resp = dispatch_one(ServerContext::new(dir.path()), &req).unwrap();
        let wire: Value = serde_json::from_str(&resp).unwrap();
        let tools = wire["result"]["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), default_tools().len());
        for tool in tools {
            let name = tool["name"].as_str().expect("tool name");
            let ann = tool["annotations"]
                .as_object()
                .unwrap_or_else(|| panic!("tool `{name}` missing annotations object on wire"));
            assert!(
                ann.get("title")
                    .and_then(Value::as_str)
                    .is_some_and(|t| !t.is_empty()),
                "tool `{name}` missing title"
            );
            for key in [
                "readOnlyHint",
                "destructiveHint",
                "idempotentHint",
                "openWorldHint",
            ] {
                assert!(
                    ann.get(key).is_some_and(Value::is_boolean),
                    "tool `{name}` missing boolean `{key}` in annotations: {ann:?}"
                );
            }
        }
    }

    #[test]
    fn protocol_version_remains_2024_11_05() {
        assert_eq!(PROTOCOL_VERSION, "2024-11-05");
        let dir = tempfile::tempdir().unwrap();
        let req = json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "initialize",
            "params": {}
        })
        .to_string();
        let resp = dispatch_one(ServerContext::new(dir.path()), &req).unwrap();
        let wire: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(wire["result"]["protocolVersion"], "2024-11-05");
    }
}
