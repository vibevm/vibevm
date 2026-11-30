# POLY-MODEL-UNITS-6

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The MCP tool `units_query` (optional `address_prefix`, `kind`, `space`, `key`, `limit`; no `path`) returns the `vibe-units-report/1` document as `structuredContent` and its text form as text, through the same `vibe_requirements::units::units_query` the command uses, refuses an unknown member or a bad value before reading anything, and is served by `default_tools()` and taught by the skill template.

**Write.** `crates/vibe-mcp/src/tools/units_query.rs` (new), `crates/vibe-mcp/src/tools.rs`, `crates/vibe-mcp/src/skill_template.md`, `crates/vibe-mcp/tests/tools_oracle.rs`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-mcp --test tools_oracle units_query`

**Depends on.** POLY-MODEL-UNITS-5 (the spec edit of this entry marks the command-and-tool fact `UNITS-QUERY-SURFACES` done, which needs the command of POLY-MODEL-UNITS-5; the tool's own code needs `text::render` of POLY-MODEL-UNITS-4 and `units_query` of POLY-MODEL-UNITS-7, both prerequisites of POLY-MODEL-UNITS-5)

**Read first.**
- `crates/vibe-mcp/src/tools/requirements_query.rs`: the whole file (the cell, `deny_unknown_fields` arguments, `parse_query`, `run`, `refuse`, `typed_chain`) — the pattern this tool copies
- `crates/vibe-mcp/src/tools.rs`: `default_tools`, the `pub mod requirements_query;` / `pub use requirements_query::RequirementsQueryMcpTool;` lines
- `crates/vibe-mcp/src/tools/output.rs`: `ToolOutput::executed`, `structured`, `text`
- `crates/vibe-mcp/src/context.rs`: `ServerContext::new`, `project_root`, `lifecycle_policy`
- `crates/vibe-mcp/src/install.rs`: test `every_served_tool_is_named_in_the_skill_template` (why the template must name the tool)
- `crates/vibe-mcp/src/skill_template.md`: the `requirements_query(address_prefix?, limit?, relations?)` bullet
- `crates/vibe-mcp/tests/tools_oracle.rs`: the `use vibe_mcp::tools::{..}` list and `query_cell_answers_through_the_shared_library`
- `crates/vibe-requirements/src/units/mod.rs`: `UnitsQuery`, `UnitsQueryError`, `UNITS_LIMIT_MIN`, `UNITS_LIMIT_MAX`, `UnitKind`, `UnitSpace` (POLY-MODEL-UNITS-3), `text::render` (POLY-MODEL-UNITS-4), `UnitsContext`, `units_query` (POLY-MODEL-UNITS-7)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES. Status: UNITS-QUERY-SURFACES becomes impl/done in this entry (the command landed in POLY-MODEL-UNITS-5).

**Decisions already made.**
- The cell is `pub struct UnitsQueryMcpTool;` with `#[cell(seam = "McpTool", variant = "units_query")]` and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")]`, in `crates/vibe-mcp/src/tools/units_query.rs`, whose header is `//! MCP `units_query` — the read-only units answer over MCP (PROP-078 ##UNITS-QUERY-SURFACES): the same vibe-units-report/1 document `vibe units --json` prints, from the same vibe_requirements::units::units_query call.` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");`.
- Arguments: a private `#[derive(Debug, serde::Deserialize)] #[serde(deny_unknown_fields)] struct UnitsQueryArgs` with `address_prefix`, `kind`, `space`, `key` (each `#[serde(default)] Option<String>`) and `#[serde(default = "default_limit")] limit: u32`, `fn default_limit() -> u32 { UnitsQuery::default().limit() }`. `Value::Null` normalises to `{}`; a scalar or array refuses. The decoded values go to `UnitsQuery::try_new` before any filesystem access; its refusal becomes `ToolError::InvalidArguments(typed_chain(&error))`.
- Refusal messages of the parser, exactly:
  ```
  `units_query` takes an object with the optional members `address_prefix`, `kind`, `space`, `key` and `limit` — got {other}
  `units_query` takes only the optional members `address_prefix`, `kind`, `space`, `key` and `limit`; there is deliberately no `path`: {error}
  ```
- Descriptor: name `units_query`; description:
  ```
  List the units that have a kind (req, scenario, principle, prop, design, guide) in this project and in the packages its lock selects: address, kind, key, label, parent, space (baseline, change, closed), digest and relations with their state. Returns the vibe-units-report/1 document as structuredContent (identical to the CLI's `vibe units --json`) plus its text form. Ask space=baseline for what is in force now. All arguments are optional; there is deliberately no `path`: the project is fixed when this MCP server starts. Read-only and algorithmic: nothing is synced, written, installed or sent anywhere, and no model is called.
  ```
  input schema `{"type": "object", "properties": {...}, "additionalProperties": false}` with `address_prefix` (`"type": "string"`), `kind` (`"type": "string"`, `"enum"` = `UnitKind::ALL` mapped through `as_str`), `space` (`"type": "string"`, `"enum"` = `UnitSpace::ALL` mapped through `as_str`), `key` (`"type": "string"`), `limit` (`"type": "integer"`, `"minimum": UNITS_LIMIT_MIN`, `"maximum": UNITS_LIMIT_MAX`, `"default": default_limit()`), each with a one-sentence `"description"`. No member is required.
- `run`: `let query = parse_query(args)?;` then `let selected = Workspace::discover_selected(&ctx.project_root).ok();`, `UnitsContext { selected_root: selected.as_ref().map_or_else(|| ctx.project_root.clone(), |s| s.selected_root.clone()), observed_at: chrono::Utc::now(), materialized_format: selected.as_ref().map(|s| vibe_orchestrator::resolve_spec_format(&s.workspace.root_manifest, ctx.lifecycle_policy.spec_format_default)) }`, `units_query(&query, &context).map_err(refuse)?`, then `ToolOutput::executed(serde_json::to_value(&report)?, vibe_requirements::units::text::render(&report))` (a serialisation failure is `ToolError::Internal(format!("serialising the units report: {error}"))`). `refuse` maps `UnitsQueryError::InvalidQuery` to `InvalidArguments`, `UnitsQueryError::Query(QueryError::Invariant(_) | QueryError::Wire { .. })` to `Internal`, every other `Query(_)` to `ToolError::Io(std::io::Error::other(text))`. `typed_chain` is a private copy of the helper in `requirements_query.rs`.
- Registration: `Box::new(UnitsQueryMcpTool),` directly after `Box::new(RequirementsQueryMcpTool),` in `default_tools`, and `pub mod units_query;` / `pub use units_query::UnitsQueryMcpTool;` directly after the `requirements_query` lines of `tools.rs`.
- Skill template bullet, inserted directly after the `requirements_query` bullet:
  ```markdown
  - **`units_query(address_prefix?, kind?, space?, key?, limit?)`** — list the
    units that have a kind (`req`, `scenario`, `principle`, `prop`, `design`,
    `guide`) in this project and in the packages its lock selects: address,
    kind, key, label, parent, space (`baseline`, `change`, `closed`), digest
    and relations with their state. It returns the `vibe-units-report/1`
    document, the same one `vibe units --json` prints, and no unit text. Ask
    `space="baseline"` for what is in force now. Read-only: no sync, project
    write, provider or LLM call.
  ```
- Gates: vibe-mcp is gated and in `gated_pub_doctest`: the public struct carries the compiled doctest below; no `unwrap`/`expect` in production code. File budget: `tools.rs` is 563 lines and grows by 3; the new file stays under 600. The cell is referenced from `tests/tools_oracle.rs` (conform `cell-has-oracle`). `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `tools/units_query.rs` as decided, with this doc comment and doctest on the struct:
   ```rust
   /// MCP `units_query`: list the kinded units of this project and of the
   /// packages its lock selects — the same document the CLI's
   /// `vibe units --json` prints, because both call
   /// `vibe_requirements::units::units_query`.
   ///
   /// ```
   /// use vibe_mcp::tools::{McpTool, UnitsQueryMcpTool};
   ///
   /// let descriptor = UnitsQueryMcpTool.descriptor();
   /// assert_eq!(descriptor.name, "units_query");
   /// assert!(descriptor.input_schema["required"].is_null());
   /// let properties = descriptor.input_schema["properties"].as_object().unwrap();
   /// assert_eq!(properties.len(), 5);
   /// assert!(properties.get("path").is_none());
   /// assert_eq!(descriptor.input_schema["properties"]["limit"]["default"], 100);
   /// assert_eq!(descriptor.input_schema["properties"]["limit"]["maximum"], 256);
   /// ```
   ```
2. Register the cell in `tools.rs`; add the skill-template bullet.
3. In `tests/tools_oracle.rs` add `UnitsQueryMcpTool` to the `use vibe_mcp::tools::{..}` list, `ToolError` to the `use vibe_mcp::{ServerContext, dispatch_one};` line (it is the crate-root `pub enum ToolError`), and this fixture:
   ```rust
   const UNITS_SESSION: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <Idle title=\"Idle\" kind=\"req\" key=\"Idle timeout\">\n",
       "    <p>The system SHALL end an idle session.</p>\n",
       "  </Idle>\n",
       "  <Least title=\"Least\" kind=\"principle\">\n",
       "    <p>Grant only what a task needs.</p>\n",
       "  </Least>\n",
       "</spec>\n",
   );
   ```
   and a helper `units_project()` returning `(tempfile::TempDir, ServerContext)` that writes `vibe.toml` = `[project]\ngroup = "org.example"\nname = "demo"\nversion = "0.1.0"\n` and `UNITS_SESSION` at `vibe_core::layout::current_specs_root().join("common/SESSION.xml")`, with `ServerContext::new(dir.path().to_path_buf())`.
4. Tests in `tools_oracle.rs`, every name containing `units_query`:
   - `units_query_cell_answers_through_the_shared_library`: `UnitsQueryMcpTool.run(&json!({}), &ctx)` succeeds, `is_error()` is false, `structured()["protocol"] == "vibe-units-report/1"`, the `units` addresses are `spec://org.example/demo/common/SESSION#Idle` then `spec://org.example/demo/common/SESSION#Least`, and `text()` starts with `units 1: units=2 truncated=false`; `run(&json!({"kind": "principle"}), &ctx)` gives only `spec://org.example/demo/common/SESSION#Least` and echoes `structured()["query"]["kind"] == "principle"`.
   - `units_query_cell_refuses_bad_arguments_before_reading`: each of `json!({"path": "."})`, `json!({"kind": "requirement"})`, `json!({"space": "draft"})`, `json!({"limit": 0})`, `json!({"address_prefix": "org.example/demo"})` and `json!(7)` returns `Err(ToolError::InvalidArguments(_))`, and the project gains no `.vibe` directory.
   - `units_query_is_served_by_default_tools`: the names of `default_tools()` contain `units_query`.
5. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `<UNITS-QUERY-SURFACES fact="true" status="spec/done">` to `<UNITS-QUERY-SURFACES fact="true" status="impl/done">`. Run the check, then `cargo test -p vibe-mcp --lib install::` (the skill-template test), `cargo test -p vibe-mcp --doc`, `cargo fmt -p vibe-mcp` and `cargo clippy -p vibe-mcp --all-targets -- -D warnings`.

**Not in this entry.** A `relations` or `path` argument, relation states beyond `resolved`/`missing`, and any change to `requirements_query` or to `vibe-requirements`.

Entries that write `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
