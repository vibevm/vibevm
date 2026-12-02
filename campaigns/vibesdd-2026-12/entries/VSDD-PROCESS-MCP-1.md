# VSDD-PROCESS-MCP-1

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** MCP process_status returns the CLI JSON bytes for identical change and gate selection and rejects undeclared arguments.

**Write.** `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/tools/process_status.rs`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-mcp/tests/tools_oracle.rs`, `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`, `crates/vibe-mcp/tests/strict_arguments_sweep.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test tools_oracle process_status_matches_cli_report_bytes`

**Depends on.** `VSDD-PROCESS-GATES-5`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-mcp/src/tools.rs`: default_tools and McpTool
- `crates/vibe-mcp/src/tools/change_query.rs`: descriptor and ToolError mapping
- `crates/vibe-mcp/src/tools/output.rs`: ToolOutput::executed(structured,text)
- `crates/vibe-mcp/src/skill_template.md`: change_query usage table
- `crates/vibe-mcp/tests/tools_oracle.rs`: dispatch_one and project_with_locked
- `crates/vibe-cli/src/commands/process.rs`: serde_json::to_string_pretty and println
- `crates/vibe-requirements/src/process.rs`: process_status
- `crates/vibe-mcp/tests/strict_arguments_sweep.rs`: every_default_tool_refuses_an_unknown_member

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-STATUS-MCP`. Status: `PROP-088#PROCESS-STATUS-MCP` become impl/done in this entry.

**Decisions already made.**
- ProcessStatusMcpTool, exported via tools.rs. Args { change:String, #[serde(default)] with_gates:bool } with deny_unknown_fields; absent=false, null/wrong type refused. Schema object requires change, disallows additionalProperties. Serialize separately with `serde_json::to_value(&report).map_err(|e| ToolError::Internal(e.to_string()))?` and `serde_json::to_string_pretty(&report).map_err(|e| ToolError::Internal(e.to_string()))?`, then `ToolOutput::executed(structured,format!("{pretty}\n"))`; byte parity is for MCP content[0].text, not JSON-RPC envelope; structuredContent equals parsed CLI object. Never render bytes through Value which may sort keys.
- Baseline wc -l (0 = new): tools.rs=600, process_status.rs=0, skill_template.md=435, tools_oracle.rs=600, strict_arguments_sweep.rs=170, PROP-088-authored-processes-gates-and-bootstrap.xml=40. Keep every src file <600 lines and this patch ≤500 changed lines. New Rust files: first item `specmark::scope!` for the first URI above; public functions `#[specmark::spec(implements = URI)]`; tests `#[specmark::verifies(URI)]`, using literal URIs. Compiled docs for public lib.rs items/public traits, no production unwrap/expect, cargo fmt, clippy -D warnings. Lead regenerates specmap.json.

**Tests and steps.**
1. Annotate the public type `#[cell(seam = "McpTool", variant = "process_status")]` and put a compiled descriptor example on it following ChangeQueryMcpTool; run `cargo test -p vibe-mcp --doc` and `cargo xtask conform check`. Register exactly once beside ChangeQueryMcpTool, document tool name/keys and read-only /1 or /2 in skill_template.md. Map invalid args before filesystem use, domain errors to io_error in pattern of change_query.rs. Call process_status(&ctx.project_root,&args.change,args.with_gates) directly.
2. Add `("process_status", json!({"change":"001-desk"}), true)` to strict_arguments_sweep.rs’s cases; the sweep injects __unexpected__ itself. In addition to the new parity oracle, run `bash tools/cargo-test-ran.sh -p vibe-mcp --test strict_arguments_sweep every_default_tool_refuses_an_unknown_member`. In tools_oracle.rs exercise descriptor membership (not total), real tools/call, unknown fields, missing change, null/string with_gates. Use Spec Kit project and empty `specs/001-desk` directory; get cli bytes from a freshly built `cargo run --quiet -p vibe-cli --bin vibe -- --json process status --change 001-desk --path <fixture>` in test, additionally passing --with-gates only for true. Run child Cargo from workspace, separate stdout/stderr, never assume target/debug/vibe exists.
3. Add `process_status_matches_cli_report_bytes` with the following fixture and assertions:
```toml
[project]
name="desk"
version="1.0.0"
[[project.sources]]
directory="."
media="text/markdown"
interpretation="dialect"
role="spec"
loading="scan"
dialect="speckit"
edition="1.4"
mount="specs"
```
Compare stdout bytes including LF against returned text, structured JSON against parsed stdout for absent/false/true. Repeat with project.process=desk and one review gate, asserting /2 also without flag; both front ends must agree on refusal for unknown change.
4. On exactly these opening fact tags change `status="spec/done"` to `status="impl/done"`: `PROP-088#PROCESS-STATUS-MCP`. Do not edit their prose.

**Not in this entry.** Global MCP protocol changes, mutation tools, and hard-coded tool totals.

Entries that write crates/vibe-mcp/src/tools.rs run one after another. Entries that write crates/vibe-mcp/src/tools/process_status.rs run one after another. Entries that write crates/vibe-mcp/src/skill_template.md run one after another. Entries that write crates/vibe-mcp/tests/tools_oracle.rs run one after another. Entries that write vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml run one after another. Entries that write crates/vibe-mcp/tests/strict_arguments_sweep.rs run one after another.
