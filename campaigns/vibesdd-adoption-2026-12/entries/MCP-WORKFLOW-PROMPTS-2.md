# MCP-WORKFLOW-PROMPTS-2

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Both transports share the CLI envelope encoder, fixed owner verifier and a held workspace grant.

**Write.** `crates/vibe-workflow/src/lib.rs`, `crates/vibe-workflow/src/envelope.rs`, `crates/vibe-cli/src/commands/workflow/render.rs`, `crates/vibe-mcp/Cargo.toml`, `Cargo.lock`, `crates/vibe-mcp/src/context.rs`, `crates/vibe-mcp/src/workflow_grant.rs`, `crates/vibe-mcp/src/lib.rs`, `crates/vibe-mcp/tests/workflow_grant.rs`, `crates/vibe-workflow/src/state.rs`, `crates/vibe-workflow/src/relocation.rs`, `crates/vibe-workflow/src/import.rs`, `crates/vibe-workflow/src/frontier.rs`, `crates/vibe-workflow/src/diagnose.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test workflow_grant held_root_survives_rebinding -- --exact && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_cli workflow_cli_contract -- --exact`

**Depends on.** MCP-WORKFLOW-PROMPTS-1, WF-CORE-MODEL, WF-PORTABLE-STORE, WF-FRONTIER-ENGINE, WF-DIAGNOSE-CLI, SLOP-TELEMETRY-RATCHET

**Read first.** `crates/vibe-mcp/src/tools.rs` (McpTool, default_tools); `crates/vibe-mcp/src/tools/args.rs` (decode_args); `crates/vibe-mcp/src/tools/output.rs` (executed, executed_failure); `crates/vibe-mcp/src/context.rs` (ServerContext::project_root); `crates/vibe-mcp/src/agentic.rs` (Intent, InferenceBackend, InlineBackend); `crates/vibe-mcp/tests/strict_arguments_sweep.rs` (every_default_tool_refuses_an_unknown_member); `crates/vibe-cli/src/cli/workflow.rs` (prerequisite CLI verb arguments); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (MCP-WORKFLOW-TOOLS).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS.

**Decisions already made.** Limit this atom to 500 authored lines, each Rust file to 600. Preserve specmark scope/implementation and test verification edges; fmt, clippy -D warnings, zero new conform findings. No generated specmap edits.

**Tests and steps.**
1. Extract the existing CLI success/refusal serializer into `vibe_workflow::envelope`; encode once to compact canonical UTF-8 bytes plus the corresponding structured value. CLI appends its output terminator; MCP returns these exact bytes as text without reserialization. Keep expected predecessor, error codes, prompt and all status fields. No CLI parser or transport in workflow. Add `vibe-workflow.workspace = true` to MCP and regenerate only the derived lock delta. Both adapters use M1 `vibe_workflow::trust::TrustStore`, backed by `ring = "0.17"` Ed25519; no second verifier, CLI import, key override, shell or external trust service.
2. Add a held workflow grant to MCP context: acquire `vibe_safefs::Project::open` once at the trusted workspace when establishing the server/context; keep and propagate the handle (or a retained open failure) across calls and clones. Do not initialize a workflow directory just to acquire it. A decoded request cannot reopen the root via `ctx.project_root`: retain pinned no-follow descendants for reading evidence/proof, store resolution, custom placement and all writes/publication. Reject an outside locator even when supplied locally; check identity before effects and fail `WF-UNSAFE-PATH` on rebound paths. No lexical-check-then-reopen fallback. Preserve old non-workflow context users. Expose grant-taking variants for existing operations where the CLI convenience API takes a path; move the existing bodies rather than recreating the engine. A caller passing the held Project must not fall through to the convenience opener. Test at an actual state read and publication, not just by opening the grant.
3. Test an existing leaf/ancestor link and a deterministic rename/rebind after acquisition; read and write probes must refuse with the outside sentinel and store unchanged. Ensure CLI keeps its preexisting success and refusal bytes via the retained wrapper. Registration follows in -4/-5.

**Not in this entry.** No new workflow transitions or pack changes.

**Size budget (authored lines).** 160 grant and call-site changes, 100 encoder/Cargo, 135 confinement tests, 65 integration; count tests, fixtures and host scaffold. Hard ceiling 500.

Entries that write crates/vibe-workflow/src/lib.rs run one after another.
Entries that write crates/vibe-workflow/src/envelope.rs run one after another.
Entries that write crates/vibe-cli/src/commands/workflow/render.rs run one after another.
Entries that write crates/vibe-mcp/Cargo.toml run one after another.
Entries that write Cargo.lock run one after another.
Entries that write crates/vibe-mcp/src/context.rs run one after another.
Entries that write crates/vibe-mcp/src/workflow_grant.rs run one after another.
Entries that write crates/vibe-mcp/src/lib.rs run one after another.
Entries that write crates/vibe-mcp/tests/workflow_grant.rs run one after another.
Entries that write crates/vibe-workflow/src/state.rs run one after another.
Entries that write crates/vibe-workflow/src/relocation.rs run one after another.
Entries that write crates/vibe-workflow/src/import.rs run one after another.
Entries that write crates/vibe-workflow/src/frontier.rs run one after another.
Entries that write crates/vibe-workflow/src/diagnose.rs run one after another.
