# VSDD-REVIEW-COVERAGE-S4-7

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The coverage_query MCP tool validates its exact argument object before any project read and returns the CLI coverage document.

**Write.** `crates/vibe-mcp/src/tools/coverage_query.rs`, `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-mcp/tests/tools_oracle.rs`, `crates/vibe-mcp/tests/tools_oracle/coverage.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test tools_oracle coverage_mcp_validates_before_read_and_returns_library_rows`

**Depends on.** `VSDD-REVIEW-COVERAGE-S4-6`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-mcp/src/tools/change_query.rs`: McpTool, descriptor, run, args-before-discovery
- `crates/vibe-mcp/src/tools.rs`: default_tools and public exports
- `crates/vibe-mcp/src/skill_template.md`: tool inventory
- `crates/vibe-mcp/tests/tools_oracle.rs`: ServerContext, dispatch_one and out-of-line oracle modules
- `crates/vibe-requirements/src/coverage/query.rs`: coverage_query
- `crates/vibe-requirements/src/coverage/evidence.rs`: parse_evidence
- `crates/vibe-safefs/src/component.rs`: split_relative

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-MCP`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-IS-NOT-A-VERDICT`. Status: `COVERAGE-MCP` become impl/done in this entry.

**Decisions already made.**
- Register CoverageQueryMcpTool as cell variant coverage_query. Schema object additionalProperties:false, properties change/prefix/evidence strings, oneOf required change vs required prefix. Deserializer rejects unknown, explicit null, incorrect types, missing/both selectors, empty strings, malformed URI prefix, malformed qualified change name and nonportable evidence path BEFORE Workspace::discover_selected or any file read. No endpoint args accepting root/path/against. Call coverage::validate_query from COVERAGE-S4-5 before discovery; call vibe_safefs::split_relative for supplied evidence before discovery (existing MCP dependency). Open only beneath ctx.project_root via Project::read_file_snapshot_bounded(relative,isize::MAX as usize); this verifies regular/single-link before consuming bytes, rechecks links/identity and final name after collection. None or Err refuses before JSON decoding, no fallback to read_source_bytes. Pass held snapshot.bytes through parse_evidence. Return ToolError::InvalidArguments for invalid input and ToolOutput::ok(serde_json::to_value(report).map_err(|e| ToolError::Internal(e.to_string()))?) for success; translate typed query refusal to one ToolError with no report.
- Baseline file lines: coverage_query.rs=new, tools.rs=600, skill_template.md=435, tools_oracle.rs=600, coverage.rs=new, PROP-087-change-review-replay-and-coverage.xml=44. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Declare pub mod and reexport in tools.rs, add Box::new(CoverageQueryMcpTool) once to default_tools, add skill description and argument list to template. Admit schema and runtime identically. At server ctx.project_root inject same HostTraceCoverage as CLI and UTC day, pass the resolved SpecFormat from the same resolver and server lifecycle policy as units_query. Put a compiled descriptor example on CoverageQueryMcpTool itself asserting its name and selector schema; run `cargo test -p vibe-mcp --doc` and `cargo xtask conform check` (conform.toml:gated_pub_doctest). Include out-of-line oracle with #[path = "tools_oracle/coverage.rs"]; remove three blank lines in 600-line parent before adding two module lines. No shared tool total.
2. Add `coverage_mcp_validates_before_read_and_returns_library_rows` using this literal fixture or assertion:
```
{"prefix":"spec://org.fixture/alpha/common/SESSION","evidence":"runs/report.json"}
{"change":"id","prefix":"spec://org.fixture/alpha"}
{"prefix":"spec://org.fixture/alpha","evidence":"../outside"}
```
3. Against absent project assert invalid-only calls return InvalidArguments before discovery, including null, absolute/drive, parent and unknown argument. Against real fixture assert descriptor and registry uniquely include this name and successful structured JSON equals serde_json::to_value(coverage_query()) exactly, including []/null and each snapshot label. Run the identical invalid prefixes as CLI before discovery. Compare CLI JSON with both global stamps enabled to MCP structuredContent on a manifest-omitted Markdown-default project. Absolute and parent-relative spellings of the CLI fixture refuse as MCP arguments. Symlink ancestor/leaf and hardlinked malformed JSON under a valid relative name refuse at file admission rather than a JSON parser error; use a parser-call counter at the acquisition boundary and assert zero calls. A single-link sibling with the same malformed bytes reaches the parser and fails there. Compare server root use with different process cwd without mutating global test cwd.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `COVERAGE-MCP`.

**Not in this entry.** MCP uploads, alternate workspaces or adding a verdict.

Entries that write `crates/vibe-mcp/src/tools/coverage_query.rs`, `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-mcp/tests/tools_oracle.rs`, `crates/vibe-mcp/tests/tools_oracle/coverage.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` run one after another.
