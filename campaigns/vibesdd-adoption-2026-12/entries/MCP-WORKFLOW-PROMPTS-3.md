# MCP-WORKFLOW-PROMPTS-3

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Native MCP discovery lists one workflow template and retrieves only its currently issued prompt without changing session bytes.

**Write.** `crates/vibe-mcp/src/lib.rs`, `crates/vibe-mcp/src/dispatcher.rs`, `crates/vibe-mcp/src/prompts.rs`, `crates/vibe-mcp/tests/mcp_workflow_prompts.rs`, `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`, `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`, `crates/vibe-cli/tests/workflow_mcp_parity.rs`, `vibevm/vibespecs/changes/adopt-mcp-workflow-prompts-3/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test mcp_workflow_prompts native_prompt_picker_is_read_only -- --exact && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_mcp_parity seven_tools_match_cli_bytes_and_authority -- --exact && bash tools/cargo-test-ran.sh -p vibe-cli --test workflow_mcp_parity read_tools_match_cli_without_effects -- --exact && bash tools/cargo-test-ran.sh -p vibe-mcp --test strict_arguments_sweep every_default_tool_refuses_an_unknown_member -- --exact`

**Depends on.** MCP-WORKFLOW-PROMPTS-5, WF-FRONTIER-ENGINE, WF-PORTABLE-STORE

**Read first.** `crates/vibe-mcp/src/dispatcher.rs` (dispatch_request, handle_initialize); `crates/vibe-mcp/src/lib.rs` (dispatch_one); `crates/vibe-mcp/src/jsonrpc.rs` (JsonRpcError, JsonRpcResponse); `crates/vibe-mcp/src/transport.rs` (MemoryTransport); `crates/vibe-workflow/src/prompt.rs` (StepPrompt); `crates/vibe-workflow/src/state.rs` (committed generation); `crates/vibe-cli/src/commands/workflow/render.rs` (calls shared workflow encoder); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (MCP-NATIVE-PROMPTS).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#MCP-NATIVE-PROMPTS. Status: MCP-NATIVE-PROMPTS becomes impl/done in this entry.

Status: WF-CRATE-LAYERING becomes impl/done in this entry.
Status: WF-CLI-SURFACE becomes impl/done in this entry.

**Decisions already made.**
- 598-line baseline lib.rs is below 510 after extraction; only add `mod prompts;`. Other Rust paths absent at baseline (dispatcher supplied by predecessor). Put `pub(super) fn list(req: JsonRpcRequest) -> JsonRpcResponse` and `pub(super) fn get(req: JsonRpcRequest, ctx: &ServerContext) -> JsonRpcResponse` in prompts.rs. No tool registration, mutable engine calls, retries, issue, delivery or ACK. Resolve through the existing root-confined read-only committed state lookup; no session initialization on miss.
- Unknown template, missing session on disk, unknown/non-current step or no outstanding prompt: `JsonRpcError { code:-32000,message:"Workflow prompt not found".into(),data:Some(json!({"code":"WF-PROMPT-NOT-FOUND"})) }`. Missing required string members or wrong types: `JsonRpcError::invalid_params("workflow_step requires string session_id and step_id")` (-32602); reject unknown argument keys. Check unknown name before decoding template-specific arguments. Reject paths outside the grant without following them.
- Limit each Rust file to 600 lines and this atom to 500 authored lines. Use `specmark::scope!` and `#[spec(implements = URI)]` with the full fact URI, no domain `unwrap`/`expect`, doctests on public crate-root items, `cargo fmt`, `cargo clippy -- -D warnings`, zero new conform findings; the lead regenerates `specmap.json`.

**Tests and steps.**
1. Use the same retained Project grant as the tool adapters (including locator/custom placement); canonical prompt encoding is in vibe-workflow. Route `prompts/list` and `prompts/get` directly in `dispatch_request`; add `"prompts":{"listChanged":false}` alongside tools in `handle_initialize` without changing the protocol version. Return this exact unframed list (no private session names):
```json
{"prompts":[{"name":"workflow_step","description":"Read the currently issued workflow step.","arguments":[{"name":"session_id","required":true},{"name":"step_id","required":true}]}]}
```
2. For `get`, return `description` equal to the issued title and `messages:[{role:"user",content:{type:"text",text:canonical_prompt_json}}]`; retain every field including `read_files`, `write_area`, `expected_evidence`. Compare exact IDs, not prefix or latest-step fallback.
3. In `native_prompt_picker_is_read_only` build a fresh isolated CLI with `cargo build --offline -p vibe-cli --bin vibe --target-dir <temp-target> --message-format=json` and take its reported compiler-artifact executable; once per test, never a carried binary. Start and issue using that CLI; use its actual `session_id`, `step_id`, title and serialized StepPrompt. Via `dispatch_one` (MemoryTransport) repeat initialize/list/get with distinct request IDs; compare the response bodies and the canonical CLI step. Also list on an empty root. For negative paths vary name, existing vs missing session, stale step, omitted argument, wrong type. Check result/error exclusivity, error data and no substitution.
4. Snapshot the entire consumer (including .vibe/workflow-local/<id>/locator.json, lock/journal, generations, mailbox), granted custom placement and outside sentinel before and after each request. Include an existing session without an outstanding prompt, stale step, repeated reads and a miss on an empty root; compare names, file kinds, link targets and bytes without following links. Strictly no writes on any path.
5. Through a pinned native change to the enclosing transport section of the 32-line PROP-096, preserve sibling IDs and bytes and replace only `<MCP-NATIVE-PROMPTS fact="true" status="spec/done" requires="implementation,verification">` with `<MCP-NATIVE-PROMPTS fact="true" status="impl/done" requires="implementation,verification">` after the named check passes.

6. Inspect actual Cargo metadata dependencies (workflow below CLI and MCP, no reverse edge) and all seven CLI dispatches, including M3 slop. Add separate executable `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING")]` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE")]` edges on the respective structural and seven-verb parity proofs. Only after native list/get and both parity families and sweep pass, fold the pinned PROP-093 engine and commands enclosing sections in the same bounded host change; only the named status tags may differ.

**Not in this entry.** Prompt resources, listing sessions, generating the next instruction, or package changes.

**Host completion gate.** Replace only `<WF-CRATE-LAYERING fact="true" status="spec/done" requires="implementation,verification">` with `<WF-CRATE-LAYERING fact="true" status="impl/done" requires="implementation,verification">`. Replace only `<WF-CLI-SURFACE fact="true" status="spec/done" requires="implementation,verification">` with `<WF-CLI-SURFACE fact="true" status="impl/done" requires="implementation,verification">`. Reserve only `vibevm/vibespecs/changes/adopt-mcp-workflow-prompts-3/**` for this entry’s ZERO-BYPASS declaration, payload and pin(s). Create the change with the matching bounded ID, review/check against the actual committed merge target, plan-only, then apply/close. Diff resulting PROP bytes against the original: only the named status tag(s) may change, all sibling IDs/content preserved. Before folding attach `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-NATIVE-PROMPTS")]`; `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING")]`; `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE")]` to the corresponding proving test(s); a status-only edit is not evidence.

Entries that write crates/vibe-mcp/src/lib.rs run one after another.
Entries that write crates/vibe-mcp/src/dispatcher.rs run one after another.
Entries that write crates/vibe-mcp/src/prompts.rs run one after another.
Entries that write crates/vibe-mcp/tests/mcp_workflow_prompts.rs run one after another.
Entries that write vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml run one after another.
Entries that write vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml run one after another.
Entries that write crates/vibe-cli/tests/workflow_mcp_parity.rs run one after another.
