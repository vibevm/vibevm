# MCP-WORKFLOW-PROMPTS-4

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Read-only status, diagnose and slop tools return canonical CLI bytes without writing.

**Write.** `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/tools/workflow.rs`, `crates/vibe-mcp/tests/strict_arguments_sweep.rs`, `crates/vibe-cli/tests/workflow_mcp_parity.rs`, `crates/vibe-mcp/src/tools/workflow/read.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_mcp_parity read_tools_match_cli_without_effects -- --exact && bash tools/cargo-test-ran.sh -p vibe-mcp --test strict_arguments_sweep every_default_tool_refuses_an_unknown_member -- --exact`

**Depends on.** MCP-WORKFLOW-PROMPTS-2

**Read first.** `crates/vibe-mcp/src/tools.rs` (McpTool, default_tools); `crates/vibe-mcp/src/tools/args.rs` (decode_args); `crates/vibe-mcp/src/tools/output.rs` (executed, executed_failure); `crates/vibe-mcp/src/context.rs` (ServerContext::project_root); `crates/vibe-mcp/src/agentic.rs` (Intent, InferenceBackend, InlineBackend); `crates/vibe-mcp/tests/strict_arguments_sweep.rs` (every_default_tool_refuses_an_unknown_member); `crates/vibe-cli/src/cli/workflow.rs` (prerequisite CLI verb arguments); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (MCP-WORKFLOW-TOOLS).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS.

**Decisions already made.** Limit this atom to 500 authored lines, each Rust file to 600. Preserve specmark scope/implementation and test verification edges; fmt, clippy -D warnings, zero new conform findings. No generated specmap edits.

**Tests and steps.**
1. Register `workflow_status`, `workflow_diagnose`, `workflow_slop` once via workflow::register in default_tools. Closed wire table (required plain, optional in brackets): `status: session [destination]`; `diagnose: {}`; `slop: [auto_control] [baseline] [scope]`. Strings use CLI validation/defaults. No transport `json`, `relay`, root option `path`, invented `project_root`, or prompt-only `session_id`. Descriptors use `additionalProperties:false` and runtime decode rejects every extra member. A forbidden root selector requesting escape is denied `WF-UNSAFE-PATH` without granting it; other unknowns are malformed arguments, not `WF-SESSION-NOT-FOUND`. Path values of accepted fields use the held grant; no host environment overrides from arguments.
2. Drive dispatch_one and the fresh CLI binary from paired equivalent fixtures (same physical checkout binding, commit, policy, keys, predecessor); restore original bytes in place between transports when local identity is emitted. Compare text bytes stripping only transport framing and CLI newline; structuredContent must equal the decoded original; use executed/executed_failure for domain outcomes. Prove successful advisory rows, real session and empty diagnosis; compare missing session, malformed policy and slop baseline/refusal; reject traversal in `session`, `baseline`, `scope`, linked custom `destination` and out-of-grant locator with byte-identical entire workspace and external sentinel. No session creation, mailbox, lock or retry on read.
3. Extend the real strict_arguments_sweep table for each new tool and missing existing `change_review` fixture, using valid base args and names_member=true; keep registry-set equality. Run both gates; do not flip the fact.

**Not in this entry.** No new workflow transitions or pack changes.

**Size budget (authored lines).** 135 schema/adapter, 190 paired read cases, 85 grant tests, 50 sweep/registration; count tests, fixtures and host scaffold. Hard ceiling 500.

Entries that write crates/vibe-mcp/src/tools.rs run one after another.
Entries that write crates/vibe-mcp/src/tools/workflow.rs run one after another.
Entries that write crates/vibe-mcp/tests/strict_arguments_sweep.rs run one after another.
Entries that write crates/vibe-cli/tests/workflow_mcp_parity.rs run one after another.
Entries that write crates/vibe-mcp/src/tools/workflow/read.rs run one after another.
