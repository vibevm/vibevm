# VSDD-REVIEW-CLI-MCP-2

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The change_review MCP tool returns the same JSON report as CLI review or a text-only Markdown PR view for the server project.

**Write.** `crates/vibe-mcp/src/tools/change_review.rs`, `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/tools/output.rs`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-mcp/tests/tools_oracle.rs`, `crates/vibe-mcp/tests/tools_oracle/review.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test tools_oracle change_review_mcp_json_and_text_only_markdown_share_one_report`

**Depends on.** `VSDD-REVIEW-CLI-MCP-1`, `VSDD-REVIEW-COVERAGE-S4-7`, `VSDD-FOUNDATION-PREP`

**Read first.**
- `crates/vibe-mcp/src/tools/change_query.rs`: McpTool::descriptor/run and args-before-discovery
- `crates/vibe-mcp/src/tools/output.rs`: ToolOutput private structured/text/is_error fields and into_render_parts
- `crates/vibe-mcp/src/tools.rs`: default_tools and pub exports
- `crates/vibe-mcp/src/skill_template.md`: tool inventory
- `crates/vibe-mcp/tests/tools_oracle.rs`: ServerContext and dispatch_one
- `crates/vibe-requirements/src/change/review/mod.rs`: review_change
- `crates/vibe-requirements/src/change/review/render.rs`: render_markdown
- `crates/vibe-trace/src/providers.rs`: HostTraceCoverage

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-MCP`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT`, `spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-IS-NOT-A-VERDICT`, `spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-IS-NOT-A-VERDICT`. Status: `PROP-087#REVIEW-MCP`, `PROP-087#COVERAGE-DENOMINATOR`, `PROP-087#COVERAGE-EVIDENCE`, `PROP-087#COVERAGE-STATES`, `PROP-087#COVERAGE-REPORT`, `PROP-087#COVERAGE-IS-NOT-A-VERDICT`, `PROP-087#REVIEW-IS-NOT-A-VERDICT` become impl/done in this entry.

**Decisions already made.**
- Register ChangeReviewMcpTool as cell variant change_review. Schema: object, required [id], additionalProperties=false, id/against string, with_coverage boolean, format string enum [json,markdown]. Validate exact keys and types including explicit null, nonempty id/ref with valid optional qualifier; absent with_coverage=false, absent format=json. Invalid args refuse before any read. Use ToolOutput::ok for JSON; add ToolOutput::success_text(text:impl Into<String>)->Self returning structured:None,text,is_error:false for Markdown (the only prior text-only constructor signals failure). No fabricated null structuredContent. On the public ChangeReviewMcpTool type itself put a compiled descriptor doctest checking name and exact allowed format enum [json, markdown]; run `cargo test -p vibe-mcp --doc` and `cargo xtask conform check` for conform.toml:gated_pub_doctest.
- Baseline file lines: change_review.rs=new, tools.rs=600, output.rs=548, skill_template.md=435, tools_oracle.rs=600, review.rs=new, PROP-087-change-review-replay-and-coverage.xml=44. ≤500 changed lines, Rust src <600. specmark::scope! first; annotate implements/verifies with cited URIs; no production unwrap/expect; doctest pub lib.rs items and public traits; cargo fmt, clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Wire module/reexport and one default_tools cell, one skill_template.md item with exact arguments; attach #[path="tools_oracle/review.rs"] to tools_oracle.rs, reclaim blank/comment lines to keep parent ≤600. Validate before Workspace::discover_selected(ctx.project_root), inject same UTC-day, adapter and review_change as CLI; success uses one report even with refused rows. Pass invalid IDs/against after semantic selection to ToolError with no partial output. Never read arbitrary client root.
2. Add `change_review_mcp_json_and_text_only_markdown_share_one_report` using these literal cases:
```
{"id":"native:chg-0123456789abcdef0123456789abcdef","format":"json","with_coverage":true}
{"id":"chg-0123456789abcdef0123456789abcdef","format":"markdown"}
{"id":"chg-0123456789abcdef0123456789abcdef","format":"text"}
```
3. Against absent root assert bad type/null/unknown path key/missing id/format=text returns InvalidArguments before discovery. In real fixture compare registered JSON structuredContent to direct review_change serialization, Markdown text exactly to render_markdown on same report, exactly one content item of type text containing that Markdown, no structuredContent member and isError == false on markdown. Check --against-equivalent args run native replay and preserve display_ref/OID. No registry totals. With coverage requested, compare typed rows/snapshot to coverage_for_evaluation; missing map rows and no evidence do not claim readiness.
4. In `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` replace `status="spec/done"` by `status="impl/done"` only on the opening tags `REVIEW-MCP`, `COVERAGE-DENOMINATOR`, `COVERAGE-EVIDENCE`, `COVERAGE-STATES`, `COVERAGE-REPORT`, `COVERAGE-IS-NOT-A-VERDICT`, `REVIEW-IS-NOT-A-VERDICT`.

**Not in this entry.** Arbitrary evidence paths in change_review, new wire schemas or transmitting GitHub comments.

Entries that write `crates/vibe-mcp/src/tools/change_review.rs`, `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/tools/output.rs`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-mcp/tests/tools_oracle.rs`, `crates/vibe-mcp/tests/tools_oracle/review.rs`, `vibevm/vibespecs/common/PROP-087-change-review-replay-and-coverage.xml` run one after another.
