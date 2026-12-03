specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-MCP");

use std::path::Path;

use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use specmark::{cell, spec};
use vibe_requirements::coverage::{CoverageQuery, coverage_query, parse_evidence, validate_query};
use vibe_safefs::{Project, split_relative};
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::Workspace;

use super::{McpTool, ToolOutput};
use crate::{ServerContext, ToolDescriptor, ToolError};

/// Query coverage for one change or address prefix in the server's project.
///
/// ```
/// use vibe_mcp::tools::{CoverageQueryMcpTool, McpTool};
/// let descriptor = CoverageQueryMcpTool.descriptor();
/// assert_eq!(descriptor.name, "coverage_query");
/// assert_eq!(descriptor.input_schema["oneOf"], serde_json::json!([
///     {"required": ["change"]}, {"required": ["prefix"]}
/// ]));
/// ```
#[cell(seam = "McpTool", variant = "coverage_query")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-MCP")]
pub struct CoverageQueryMcpTool;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Arguments {
    #[serde(default, deserialize_with = "present_string")]
    change: Option<String>,
    #[serde(default, deserialize_with = "present_string")]
    prefix: Option<String>,
    #[serde(default, deserialize_with = "present_string")]
    evidence: Option<String>,
}

// Only omission means None; an explicit null is not a string.
fn present_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

fn invalid(error: impl std::fmt::Display) -> ToolError {
    ToolError::InvalidArguments(error.to_string())
}

fn read_evidence<T>(
    root: &Path,
    relative: &str,
    parse: impl FnOnce(&[u8]) -> Result<T, ToolError>,
) -> Result<T, ToolError> {
    let snapshot = Project::open(root)
        .and_then(|p| p.read_file_snapshot_bounded(relative, isize::MAX as usize))
        .map_err(|e| invalid(format!("cannot read coverage evidence `{relative}`: {e}")))?
        .ok_or_else(|| invalid(format!("missing coverage evidence `{relative}`")))?;
    parse(&snapshot.bytes)
}

impl McpTool for CoverageQueryMcpTool {
    fn descriptor(&self) -> ToolDescriptor {
        ToolDescriptor {
            name: "coverage_query".into(),
            description: "Return the same vibe-coverage-report/1 document as `vibe coverage --json` for one change or spec:// address prefix. Optional evidence is a portable file path relative to the server project root.".into(),
            input_schema: json!({"type":"object", "additionalProperties":false,
                "properties":{
                    "change":{"type":"string", "minLength":1},
                    "prefix":{"type":"string", "pattern":"^spec://"},
                    "evidence":{"type":"string", "minLength":1}
                },
                "oneOf":[{"required":["change"]},{"required":["prefix"]}]
            }),
        }
    }

    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        if !args.is_object() {
            return Err(invalid("`coverage_query` takes an object"));
        }
        let Arguments {
            change,
            prefix,
            evidence,
        } = Arguments::deserialize(args).map_err(invalid)?;
        let query = CoverageQuery { change, prefix };
        validate_query(&query).map_err(invalid)?;
        if let Some(path) = &evidence {
            split_relative(path).map_err(invalid)?;
        }
        let selected = Workspace::discover_selected(&ctx.project_root)
            .map_err(|e| ToolError::Io(std::io::Error::other(e.to_string())))?;
        let format = vibe_orchestrator::resolve_spec_format(
            &selected.workspace.root_manifest,
            ctx.lifecycle_policy.spec_format_default,
        );
        let records = match evidence {
            Some(path) => read_evidence(&ctx.project_root, &path, |bytes| {
                parse_evidence(bytes).map_err(invalid)
            })?,
            None => Vec::new(),
        };
        let report = coverage_query(
            &selected,
            &query,
            format,
            &records,
            &chrono::Utc::now().date_naive().to_string(),
            &HostTraceCoverage,
        )
        .map_err(invalid)?;
        Ok(ToolOutput::ok(
            serde_json::to_value(report).map_err(|e| ToolError::Internal(e.to_string()))?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-MCP")]
    fn evidence_parser_only_receives_admitted_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("runs")).unwrap();
        for path in ["runs/single", "runs/shared"] {
            std::fs::write(root.join(path), b"not json").unwrap();
        }
        std::fs::hard_link(root.join("runs/shared"), root.join("hard")).unwrap();
        let calls = std::cell::Cell::new(0);
        let parse = |bytes: &[u8]| {
            calls.set(calls.get() + 1);
            parse_evidence(bytes).map_err(invalid)
        };
        for path in ["hard", "runs/shared", "missing"] {
            assert!(read_evidence(root, path, parse).is_err());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink("runs", root.join("ancestor")).unwrap();
            symlink("runs/single", root.join("leaf")).unwrap();
            for path in ["ancestor/single", "leaf"] {
                assert!(read_evidence(root, path, parse).is_err());
            }
        }
        assert_eq!(calls.get(), 0);
        let err = read_evidence(root, "runs/single", parse).unwrap_err();
        assert!(err.to_string().contains("invalid evidence"));
        assert_eq!(calls.get(), 1);
    }
}
