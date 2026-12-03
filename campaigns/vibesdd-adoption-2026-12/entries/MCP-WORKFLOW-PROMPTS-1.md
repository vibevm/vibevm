# MCP-WORKFLOW-PROMPTS-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The 2024-11-05 server answers its existing requests through an extracted dispatcher while its crate root stays below 510 lines.

**Write.** `crates/vibe-mcp/src/lib.rs`, `crates/vibe-mcp/src/dispatcher.rs`, `crates/vibe-mcp/tests/dispatcher_extraction.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test dispatcher_extraction extracted_dispatcher_preserves_wire_contract -- --exact && bash tools/cargo-test-ran.sh -p vibe-mcp --lib`

**Depends on.** none

**Read first.** `crates/vibe-mcp/src/lib.rs` (Dispatcher, Server::run, dispatch_one and tests); `crates/vibe-mcp/src/jsonrpc.rs` (JsonRpcRequest, JsonRpcResponse); `crates/vibe-mcp/src/tools.rs` (McpTool and default_tools); `crates/vibe-mcp/src/transport.rs` (MemoryTransport); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (MCP-WORKFLOW-TOOLS).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS.

**Decisions already made.**
- First MCP atom. Keep the private `Dispatcher` struct in `lib.rs`. Move the entire existing `impl Dispatcher` to the child module `dispatcher.rs` with explicit imports; only `dispatch` needs `pub(super)` for the two server loops. No new public API or JSON keys. Keep `initialize_returns_protocol_version_and_server_info`, `tools_list_returns_registered_tools` and the other existing tests in place.
- `wc -l`: lib.rs 598; dispatcher.rs and dispatcher_extraction.rs absent (0). The impl occupies 107 physical lines (300–406 inclusive); moving it leaves room for the later module declaration. Limit authored changes to 500 lines and each Rust file to 600. Preserve spec edges; use `specmark::scope!` and `#[spec(implements = URI)]` with the full fact URI, no domain `unwrap`/`expect`, doctests on public crate-root items, `cargo fmt`, `cargo clippy -- -D warnings`, zero new conform findings; the lead regenerates `specmap.json`.

**Tests and steps.**
1. Add `extracted_dispatcher_preserves_wire_contract` first. Count `include_str!("../src/lib.rs").lines().count()` and require `< 510` (red at 598); this is a source-size contract, not a hard-coded registry count.
2. In the same test pass these literal lines separately through `dispatch_one(ServerContext::new(temp.path()), line)`, which constructs a `MemoryTransport`. Assert echoed IDs, protocol version, server name, `capabilities.tools.listChanged == false`, presence of `agentic_explain` in descriptors, and an unknown-tool JSON-RPC `-32601`. Do not assert tools is the only future capability.
```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"no_such_tool","arguments":{}}}
```
3. Also call `agentic_explain` with `{}` in the temp project. Compare `structuredContent` with the parsed content[0].text, require delivery=inline, original source/title/instruction, text content type, isError=false and no mailbox. Measure formatted lib.rs; run the retained library protocol tests as well as this probe.
4. Add `mod dispatcher;`, move `dispatch`, `dispatch_request`, `handle_initialize`, `handle_tools_list`, `handle_tools_call` with their existing signatures, attributes and bodies. Leave registration, notification silence, cancellation lifecycle, error projection, serial and threaded loops untouched. Drop imports only where no longer used.

**Not in this entry.** No new tools, native prompt methods, advertisement, workflow dependency or spec status change.

Entries that write crates/vibe-mcp/src/lib.rs run one after another.
Entries that write crates/vibe-mcp/src/dispatcher.rs run one after another.
Entries that write crates/vibe-mcp/tests/dispatcher_extraction.rs run one after another.
