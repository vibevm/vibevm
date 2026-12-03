# MCP-WORKFLOW-PROMPTS-5

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Four mutating tools complete seven-verb byte and authority parity with the CLI.

**Write.** `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/tools/workflow.rs`, `crates/vibe-mcp/tests/strict_arguments_sweep.rs`, `crates/vibe-cli/tests/workflow_mcp_parity.rs`, `crates/vibe-mcp/src/tools/workflow/mutate.rs`, `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`, `vibevm/vibespecs/changes/adopt-mcp-workflow-prompts-5/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_mcp_parity seven_tools_match_cli_bytes_and_authority -- --exact && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_mcp_parity read_tools_match_cli_without_effects -- --exact && bash tools/cargo-test-ran.sh -p vibe-mcp --test strict_arguments_sweep every_default_tool_refuses_an_unknown_member -- --exact`

**Depends on.** MCP-WORKFLOW-PROMPTS-4, TRACK-F-EXTERNAL-SDD-2, TRACK-R-BROWNFIELD-2

**Read first.** `crates/vibe-mcp/src/tools.rs` (McpTool, default_tools); `crates/vibe-mcp/src/tools/args.rs` (decode_args); `crates/vibe-mcp/src/tools/output.rs` (executed, executed_failure); `crates/vibe-mcp/src/context.rs` (ServerContext::project_root); `crates/vibe-mcp/src/agentic.rs` (Intent, InferenceBackend, InlineBackend); `crates/vibe-mcp/tests/strict_arguments_sweep.rs` (every_default_tool_refuses_an_unknown_member); `crates/vibe-cli/src/cli/workflow.rs` (prerequisite CLI verb arguments); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (MCP-WORKFLOW-TOOLS).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS. Status: MCP-WORKFLOW-TOOLS becomes impl/done in this entry.

**Decisions already made.** Limit this atom to 500 authored lines, each Rust file to 600. Preserve specmark scope/implementation and test verification edges; fmt, clippy -D warnings, zero new conform findings. No generated specmap edits.

**Tests and steps.**
1. Extend the same registration once with `workflow_start`, `workflow_next`, `workflow_decide`, `workflow_move`. Closed table: `start: track creation_key [control_level] [storage] [destination] [request]`; `next: session [ack] [issued_generation] [evidence] [adopt_import] [commit_digest] [destination]`; `decide: session step issued_generation [actor] [confirm_digest] [proof]`; `move: session to step issued_generation [destination]`. Match required/conditional checks of the physical CLI: generation is required for explicit mutations including decide, import adoption excludes ACK, `adopt_import` is boolean, generation unsigned integer, other fields strings. Canonical field control_level represents the CLI alias --control. Never accept path/relay or `session_id`; `--session` maps to `session`. Test strict decoding, descriptor equality and held descendants for every supported path, including `request`, destination, evidence, proof and scope. No CLI subprocesses. For delivery of an already committed issued StepPrompt only, convert to Intent and consume InlineBackend::submit; never ACK, record delivery or write relay mailbox.
2. Replay CLI and MCP sequentially from the same physical fixture identity and pristine byte/state snapshot whenever the signed material or diagnosis binds a local checkout; never compare responses from differently bound roots or normalize away identity fields. In these paired runs compare successful responses for all seven CLI/MCP verbs (including real gated decide and move) and their domain refusal envelopes/predecessors, snapshots and provenance. Use read test helpers; assert normal next at gate returns awaiting-owner, invalid explicit ACK/decision refuses without mutation. In M1 isolated OS-account fixture provision pinned public key at fixed ~/.vibe/trust/workflow-signers.toml outside workspace and inaccessible for modification by caller; separate owner test process signs actual decision material using the M1 exact signature frame and separately submit its issued-generation predecessor (never pass private key to adapter). Compare valid independent proof, unsigned, tampered, stale base/digest; neither MCP identity nor an imported unverifiable receipt clears a gate. Include linked/rebound destination, proof, evidence and forged local locator refusals with sentinel unchanged.
3. Add one valid fixture per mutating tool to strict_arguments_sweep. After all three chained wrappers pass, fold only the MCP-WORKFLOW-TOOLS status in the pinned enclosing transport section; retain all siblings. The native picker and both M1 facts remain incomplete.

**Not in this entry.** No new workflow transitions or pack changes.

**Host completion gate.** Replace only `<MCP-WORKFLOW-TOOLS fact="true" status="spec/done" requires="implementation,verification">` with `<MCP-WORKFLOW-TOOLS fact="true" status="impl/done" requires="implementation,verification">`. Reserve only `vibevm/vibespecs/changes/adopt-mcp-workflow-prompts-5/**` for this entry’s ZERO-BYPASS declaration, payload and pin(s). Create the change with the matching bounded ID, review/check against the actual committed merge target, plan-only, then apply/close. Diff resulting PROP bytes against the original: only the named status tag(s) may change, all sibling IDs/content preserved. Before folding attach `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]` to the corresponding proving test(s); a status-only edit is not evidence.

**Size budget (authored lines).** 150 mutating adapter, 215 paired fixtures/proof cases, 70 sweep/registration, 50 fold scaffold/edges; count tests, fixtures and host scaffold. Hard ceiling 500.

Entries that write crates/vibe-mcp/src/tools.rs run one after another.
Entries that write crates/vibe-mcp/src/tools/workflow.rs run one after another.
Entries that write crates/vibe-mcp/tests/strict_arguments_sweep.rs run one after another.
Entries that write crates/vibe-cli/tests/workflow_mcp_parity.rs run one after another.
Entries that write crates/vibe-mcp/src/tools/workflow/mutate.rs run one after another.
Entries that write vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml run one after another.
