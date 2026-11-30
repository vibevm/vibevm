# POLY-LINK-CHANGES-4

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The MCP tool `change_query` in mode `show` returns for a dialect change, named by its name or `<mount>:<name>`, the same `vibe-dialect-change-report/1` document that `vibe change show --json` prints, refuses an unknown or ambiguous name with `NotFound`, and its modes `list` and `check` return the documents with the dialect rows, as the CLI does.

**Write.** `crates/vibe-mcp/src/tools/change_query.rs`, `crates/vibe-mcp/tests/change_query_dialect.rs` (new), `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test change_query_dialect`

**Depends on.** POLY-LINK-CHANGES-2, ADV-SDD-CHANGE-READ-4 (it also creates the PROP-071 fact CHANGE-MCP-QUERY that step 5 extends)

**Read first.**
- `crates/vibe-mcp/src/tools/change_query.rs` (ADV-SDD-CHANGE-READ-4): `ChangeQueryMcpTool`, its `run` (the calls `list_changes`, `change_report`, `check_changes`; a show error maps to `ToolError::NotFound(error.to_string())`, list and check errors to `ToolError::Io(..)`)
- `crates/vibe-mcp/tests/change_query.rs` (ADV-SDD-CHANGE-READ-4): `ServerContext::new`, `ChangeQueryMcpTool.run(&json!(..), &ctx)`, `ToolOutput::structured()`
- `crates/vibe-requirements/src/change/report.rs` (POLY-LINK-CHANGES-2): `show_change(selected, id) -> Result<ShownChange, ModelError>`, `ShownChange` (untagged: a native change serialises as its `vibe-change-report/1`)
- `crates/vibe-mcp/src/lib.rs`: `ToolError::{InvalidArguments, NotFound, Io, Internal}`
- `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml`: CHANGE-MCP-QUERY (the tool returns the document the CLI prints, built by the same library calls)

**Spec.** In part spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES ("the MCP tools that answer the same questions"); keeps spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-MCP-QUERY true for dialect changes: that fact stays impl/done and gains one sentence in step 5 (planner decision of 2026-11-30: the sentence comes with the tool that returns the document). No status changes.

**Decisions already made.**
- The first production edit: in `run`, mode `show` calls `vibe_requirements::change::show_change(&selected, &id)` where it called `change_report(&selected, &id)`; its error keeps the mapping `ToolError::NotFound(error.to_string())`, and the value is `serde_json::to_value(&shown)` as before. A native change returns the same structured content as before (the untagged `ShownChange::Native` serialises as the report itself), so `tests/change_query.rs` stays green. `list` and `check` need no edit: `list_changes` and `check_changes` hold the dialect rows since POLY-LINK-CHANGES-2.
- The second production edit, the descriptor's description, so that it says what PROP-071 CHANGE-MCP-QUERY says after step 5. The description (ADV-SDD-CHANGE-READ-4) ends with the sentence
  ```
  structuredContent is exactly the vibe-change-list/1, vibe-change-report/1 or vibe-change-check/1 document that `vibe change ... --json` prints.
  ```
  However the string is laid out in the source, the description afterwards ends with
  ```
  structuredContent is exactly the vibe-change-list/1, vibe-change-report/1 or vibe-change-check/1 document that `vibe change ... --json` prints; for a change that a dialect recipe found, show returns the vibe-dialect-change-report/1 document.
  ```
  and every earlier character of it stays.
  Nothing else of the descriptor changes: the name, the input schema and the argument rules stay, and so does the skill template, whose bullet ("It returns the same document `vibe change ... --json` prints") stays true. No test pins this text: `tests/tools_oracle.rs` checks only the description of the tool `query`, and the descriptor doctest checks the name and `required`.
- Gates: vibe-mcp is gated: no `unwrap`/`expect` in production code. `change_query.rs` changes by one call and one sentence. clippy `-D warnings`.

**Tests and steps.**
1. Change the `show` call in `run` and the description as decided.
2. Create `crates/vibe-mcp/tests/change_query_dialect.rs` starting with `//! change_query over the changes of a dialect source (PROP-081 ##HOST-QUERIES-READ-SOURCES).`, with `use std::fs;`, `use std::path::Path;`, `use serde_json::json;`, `use vibe_mcp::ToolError;`, `use vibe_mcp::tools::{ChangeQueryMcpTool, McpTool};`, `use vibe_requirements::change::{check_changes, list_changes, show_change};` and:
   ```rust
   const MANIFEST: &str = concat!(
       "[project]\n", "group = \"org.acme\"\n", "name = \"auth\"\n", "version = \"1.0.0\"\n", "\n",
       "[[project.sources]]\n", "directory = \"openspec\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"openspec\"\n", "edition = \"2.2\"\n", "mount = \"openspec\"\n",
   );
   const SESSION: &str = concat!(
       "# Session\n", "\n", "## Purpose\n", "\n",
       "Sessions keep a user signed in between requests and end when the user is away.\n", "\n",
       "## Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 15 minutes without activity.\n", "\n",
       "#### Scenario: Active session is kept\n", "\n",
       "- **WHEN** a request arrives within 15 minutes\n", "- **THEN** the session stays open\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 15 minutes\n", "- **THEN** the session is closed\n",
   );
   const REMEMBER: &str = concat!(
       "## ADDED Requirements\n", "\n", "### Requirement: Remember me\n", "\n",
       "The system SHALL remember a signed-in user for 30 days.\n", "\n",
       "#### Scenario: Returning user\n", "\n",
       "- **WHEN** the user returns within 30 days\n", "- **THEN** the user is still signed in\n",
   );

   fn write(root: &Path, path: &str, text: &str) {
       let file = root.join(path);
       fs::create_dir_all(file.parent().unwrap()).unwrap();
       fs::write(file, text).unwrap();
   }

   fn project() -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       write(root.path(), "vibe.toml", MANIFEST);
       write(root.path(), "openspec/specs/session/spec.md", SESSION);
       write(root.path(), "openspec/changes/remember-me/specs/session/spec.md", REMEMBER);
       root
   }
   ```
3. Test `show_list_and_check_return_dialect_changes`: `let root = project(); let ctx = vibe_mcp::ServerContext::new(root.path()); let sel = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();`. `ChangeQueryMcpTool.run(&json!({"mode": "show", "id": "remember-me"}), &ctx).unwrap().structured()` equals `&serde_json::to_value(show_change(&sel, "remember-me").unwrap()).unwrap()` and has `["protocol"] == "vibe-dialect-change-report/1"` and `["mount"] == "openspec"`; the same holds for the id `openspec:remember-me`. Mode `list` gives `serde_json::to_value(list_changes(&sel).unwrap()).unwrap()`, whose `["changes"][0]["mount"] == "openspec"`; mode `check` gives `serde_json::to_value(check_changes(&sel, &[]).unwrap()).unwrap()`. `ChangeQueryMcpTool.descriptor().description.ends_with("for a change that a dialect recipe found, show returns the vibe-dialect-change-report/1 document.")` is true.
4. Test `an_unknown_dialect_change_is_not_found`: with `let root = project(); let ctx = vibe_mcp::ServerContext::new(root.path());`, `ChangeQueryMcpTool.run(&json!({"mode": "show", "id": "openspec:nope"}), &ctx)` is `Err(ToolError::NotFound(message))` and `message` contains ``no change `openspec:nope` in this project``.
5. In `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml` replace `built by the same library calls.</CHANGE-MCP-QUERY>` (it occurs once) with `built by the same library calls. For a change that a dialect recipe found, mode show returns the vibe-dialect-change-report/1 document of PROP-080#DIALECT-CHANGE-REPORT in place of vibe-change-report/1.</CHANGE-MCP-QUERY>`; change no other byte. Run the check, then `cargo test -p vibe-mcp --test change_query` (native parity unchanged), `cargo fmt -p vibe-mcp` and `cargo clippy -p vibe-mcp --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Not in this entry.** The CLI (POLY-LINK-CHANGES-3), a new tool or mode, a `path` argument, any descriptor wording beyond the one sentence decided, and skill-template wording.

Entries that write `crates/vibe-mcp/src/tools/change_query.rs` or `vibevm/vibespecs/common/PROP-071-change-bindings-and-closure.xml` run one after another.
