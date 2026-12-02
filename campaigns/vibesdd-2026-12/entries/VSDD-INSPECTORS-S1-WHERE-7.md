# VSDD-INSPECTORS-S1-WHERE-7

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** MCP where_context returns the identical ordered and limited where report and rejects unknown or out-of-range arguments.

**Write.** `crates/vibe-mcp/src/tools/where_context.rs`, `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-mcp/tests/tools_oracle.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `crates/vibe-mcp/tests/strict_arguments_sweep.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test tools_oracle where_context_matches_shared_report && bash tools/cargo-test-ran.sh -p vibe-mcp --test strict_arguments_sweep every_default_tool_refuses_an_unknown_member && bash tools/cargo-test-ran.sh -p vibe-mcp --doc WhereContextMcpTool && cargo xtask conform check`

**Depends on.** `VSDD-INSPECTORS-S1-WHERE-6`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-mcp/src/tools/select.rs`: descriptor and run.
- `crates/vibe-mcp/src/tools.rs`: default_tools and pub use.
- `crates/vibe-mcp/src/tools/args.rs`: decode_args; resolve_limit is not this tool’s bounds.
- `crates/vibe-mcp/tests/tools_oracle.rs`: project_with_specmap and default registration.
- `crates/vibe-mcp/src/skill_template.md`: select tool listing.
- `crates/vibe-workspace/src/where_ctx.rs`: inspect.
- `crates/vibe-trace/src/providers.rs`: HostCodePositions.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-MCP-TOOL`, `spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE`. Status: `WHERE-MCP-TOOL`, `WHERE-POSITION-MODE` become impl/done in this entry.

**Decisions already made.**
- WhereContextMcpTool implements McpTool; deny_unknown_fields on arguments. Name where_context; required string query, optional integer limit default 50 [1,256], additionalProperties=false. Explicit null is invalid; clamp nothing. No path argument; ctx.project_root is the authority.
- Baseline wc -l in Write order: new, 600, 435, 600, 47, 170. Limit diff to 500 changed lines; every authored src file below 600. No production unwrap/expect, new files specmark::scope! at the first cited fact, public functions #[spec(implements = URI)], public lib.rs items and traits compiled doctests. cargo fmt; clippy -D warnings; lead alone regenerates specmap.json.

**Tests and steps.**
1. Register and re-export the new tool in tools.rs, add one skill_template line `where_context — locate the editable source of a phrase or file:line`. Call inspect using HostCodePositions, decode and validate bad inputs as ToolError::InvalidArguments before inspection. Map inspection and serde_json::to_value errors explicitly to ToolError::Internal with context; return Ok(ToolOutput::ok(value)); do not emit CLI envelope.
2. Put `#[cell(seam = "McpTool", variant = "where_context")]` and a compiled descriptor example importing McpTool and WhereContextMcpTool on the public struct, following tools/select.rs. Add `("where_context", json!({"query":"needle"}), true)` to every_default_tool_refuses_an_unknown_member, whose loop adds __unexpected__; keep its exact registry-name equality. Add an oracle test, not a hard-coded global tool count. Run through default_tools and compare every JSON member and ordered hit to inspect with same root and query.
3. In `where_context_matches_shared_report` use this fixture:
~~~~text
{"query":"needle","limit":1}
{"query":"missing:4"}
{"query":"needle","path":"elsewhere"}
{"query":"needle","limit":257}
~~~~
Seed two occurrences and verify 2/1/ambiguous/truncated; in a real project_with_specmap-style project bind the manifest, scan config and annotated `crates/x/src/lib.rs:2` to `spec://org.acme/auth/D#R`; require that target on the MCP result and exact equality with inspect using HostCodePositions (no fake provider). An absent position gives not-found; final two inputs refused. Also reject {}, limit 0, null, fractional and string limits. Assert registry descriptor bounds, default and required list. Run the named Check.
4. In PROP-089 replace only `status="spec/done"` with `status="impl/done"` on the opening tags `WHERE-MCP-TOOL` and `WHERE-POSITION-MODE` after both CLI and MCP checks pass.

**Not in this entry.** Subprocess CLI invocation from MCP or global registry counts.

Entries that write `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-mcp/tests/tools_oracle.rs`, `vibevm/vibespecs/common/PROP-089-system-inspectors-and-facade.xml`, `crates/vibe-mcp/tests/strict_arguments_sweep.rs` run one after another.
