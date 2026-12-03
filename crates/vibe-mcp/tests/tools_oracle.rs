//! Behavioural oracles for the `McpTool` cells (PROP-015 §2.2, PROP-018
//! §2.8). Each cell is constructed and driven through the seam against a
//! lockfile fixture — both directly (`tool.run(...)`) and end-to-end
//! through the registered server (`dispatch_one`). This is the
//! cell-has-oracle net the replacement protocol requires (R-040): the four
//! tool cells are referenced here by name.
use serde_json::{Value, json};
use std::sync::LazyLock;
use vibe_core::manifest::CURRENT_SCHEMA_VERSION;
use vibe_mcp::tools::{
    AgenticExplainMcpTool, ListToolsMcpTool, MaterialiseSubskillMcpTool, McpTool, QueryMcpTool,
    QueryPackageMcpTool, ReadDocMcpTool, ReadSubskillMcpTool, SelectMcpTool, UnitsQueryMcpTool,
    WhereContextMcpTool, default_tools,
};
use vibe_mcp::{ServerContext, ToolError, dispatch_one};
#[path = "tools_oracle/coverage.rs"]
mod coverage;
// The dispatcher-compatibility oracles for the three result arms live
// out of line for the 600-line file budget, by the crate's own idiom.
#[path = "tools_oracle/dispatch_compat.rs"]
mod dispatch_compat;

/// The shared lockfile fixture, minted at the schema the reader accepts
/// today. Pinning the number by hand turns every oracle below into a
/// casualty of the next schema bump — the reader rejects the file before
/// a single tool cell is exercised.
static LOCKFILE_FIXTURE: LazyLock<String> = LazyLock::new(|| {
    format!(
        r#"
[meta]
generated_by = "vibe-test"
generated_at = "2026-05-05T00:00:00Z"
schema_version = {CURRENT_SCHEMA_VERSION}

[[package]]
kind = "flow"
group = "org.vibevm"
name = "wal"
version = "0.1.0"
registry = "vibespecs"
source_url = "https://github.com/vibespecs/flow-wal.git"
source_ref = "v0.1.0"
content_hash = "sha256:deadbeef"
boot_snippet = "10-flow-wal.md"
files_written = [
    "vibevm/vibespecs/flows/wal/PROTOCOL.md",
    "vibevm/vibespecs/boot/10-flow-wal.md",
]
features = ["default", "base-discipline"]
describes = "pkg:cargo/sqlx@0.8.0"
language = "ru"

[[package.subskills_active]]
path = "stack/rust"
delivery = "lazy-push"
files_written = [
    "vibevm/vibespecs/flows/wal/PROTOCOL.md",
    "vibevm/vibespecs/boot/10-flow-wal.md",
]
cache_files = [
    "vibevm/vibespecs/flows/wal/PROTOCOL.md",
    "vibevm/vibespecs/boot/10-flow-wal.md",
]

[[package.subskills_active]]
path = "sqlx/v08"
delivery = "lazy-pull"
describes = "pkg:cargo/sqlx@^0.8"
cache_files = [
    "vibevm/vibespecs/flows/wal/SQLX-NOTES.md",
]
"#
    )
});

fn project_with_locked(text: &str) -> (tempfile::TempDir, ServerContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        "[project]\nname=\"x\"\nversion=\"0.0.1\"\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("vibe.lock"), text).unwrap();
    // The machine store is injected as a dir inside the project temp
    // tree so its lifetime rides the returned TempDir and no test ever
    // touches the real `~/.vibe/cache/`. Lazy-pull fixtures plant
    // payload under `<store>/<group>/<name>/v<version>/` (PROP-010
    // §2.7 — the fetch path's layout).
    let store_root = dir.path().join("store-root");
    let ctx = ServerContext::with_store_root(dir.path().to_path_buf(), &store_root);
    (dir, ctx)
}

// --- descriptors: the seam's `describe` half ----------------------------

#[test]
fn each_cell_descriptor_names_itself() {
    assert_eq!(QueryPackageMcpTool.descriptor().name, "query_package");
    assert_eq!(ReadSubskillMcpTool.descriptor().name, "read_subskill");
    assert_eq!(
        MaterialiseSubskillMcpTool.descriptor().name,
        "materialise_subskill"
    );
    assert_eq!(AgenticExplainMcpTool.descriptor().name, "agentic_explain");
    assert_eq!(ListToolsMcpTool.descriptor().name, "list_tools");
    assert_eq!(QueryMcpTool.descriptor().name, "query");
}

// --- query (A5A-MAPSEARCH: the map-search surface over the shared library) -

/// ПРОВЕРЬ-7: the query cell is reachable by its descriptor name through `default_tools`.
#[test]
fn query_cell_is_registered_in_default_tools() {
    let names: Vec<String> = default_tools()
        .iter()
        .map(|t| t.descriptor().name)
        .collect();
    assert!(
        names.contains(&"query".to_string()),
        "query must be registered: {names:?}"
    );
    // The descriptor's description tells an agent when to reach for `query`
    // vs `explain` (the point lookup) — the routing guidance ПРОВЕРЬ-7 asks for.
    let desc = QueryMcpTool.descriptor().description;
    assert!(
        desc.contains("explain"),
        "must contrast with `explain`: {desc}"
    );
}

/// A small spec↔code tree the engine can build a real map from — the same
/// synthetic shape `vibe-trace`'s own tests plant, so the MCP test exercises
/// the *real* build path, not a stub.
fn project_with_specmap() -> (tempfile::TempDir, ServerContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("specmap.toml"),
        format!(
            "namespace = \"demo\"\nscan_roots = [\"crates/*\"]\nspec_roots = [\"{}\"]\n",
            vibe_core::machine_json_path(&vibe_core::layout::current_specs_root())
        ),
    )
    .unwrap();
    std::fs::create_dir_all(root.join(vibe_core::layout::current_specs_root())).unwrap();
    std::fs::write(
        root.join(vibe_core::layout::current_specs_root())
            .join("D.md"),
        "## The rule {#req-r}\n`req r1`\n\nIt MUST hold.\n",
    )
    .unwrap();
    let src = root.join("crates/x/src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("lib.rs"),
        concat!(
            "#[spec(implements = \"spec://demo/D#req-r\", r = 1)]\n",
            "pub fn f() {}\n\n",
            "#[verifies(\"spec://demo/D#req-r\")]\n",
            "fn t() {}\n",
        ),
    )
    .unwrap();
    let ctx = ServerContext::new(root.to_path_buf());
    (dir, ctx)
}

/// Acceptance 7: query the project through the same `vibe_trace::search::query` as the CLI.
#[test]
fn query_cell_answers_through_the_shared_library() {
    let (_dir, ctx) = project_with_specmap();
    let out = QueryMcpTool.run(&json!({"kind": "fn"}), &ctx).unwrap();
    let results = out["results"].as_array().expect("results array");
    assert!(!results.is_empty(), "the fixture plants `fn`s");
    assert!(
        results
            .iter()
            .all(|r| r["source"] == "code" && r["kind"] == "fn"),
        "every result is a code `fn`: {results:?}"
    );
    // The envelope carries the truncation facts a script branches on.
    assert_eq!(out["count"], results.len());
    assert!(out["total_matching"].is_u64());
    assert_eq!(out["truncated"], false);
    assert_eq!(out["filters"]["kind"], "fn");
}

/// `uri` returns exactly the one spec unit, end-to-end through the tool.
#[test]
fn query_cell_uri_filter_returns_exactly_one_spec_unit() {
    let (_dir, ctx) = project_with_specmap();
    let out = QueryMcpTool
        .run(&json!({"uri": "spec://demo/D#req-r"}), &ctx)
        .unwrap();
    let results = out["results"].as_array().expect("results array");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["source"], "spec");
    assert_eq!(results[0]["uri"], "spec://demo/D#req-r");
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-MCP-TOOL")]
fn where_context_matches_shared_report() -> anyhow::Result<()> {
    use std::{collections::BTreeMap, fs};
    use vibe_trace::providers::HostCodePositions;
    use vibe_workspace::where_ctx::{DEFAULT_LIMIT, inspect};

    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let ctx = ServerContext::new(&root);
    let specs = vibe_core::layout::current_specs_root();
    let uri = "spec://org.acme/auth/D#R";
    fs::create_dir_all(root.join(&specs).join("boot"))?;
    fs::create_dir_all(root.join("crates/x/src"))?;
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='org.acme'\nname='auth'\nversion='1.0.0'\n",
    )?;
    fs::write(
        root.join("specmap.toml"),
        format!(
            "namespace='org.acme/auth'\nscan_roots=['crates/*']\nspec_roots=['{}']\n",
            vibe_core::machine_json_path(&specs)
        ),
    )?;
    fs::write(root.join(&specs).join("D.md"), "## Rule {#R}\n`req r1`\n")?;
    fs::write(
        root.join("crates/x/src/lib.rs"),
        format!("#[spec(implements = \"{uri}\")]\npub fn answer() {{}}\n"),
    )?;
    let body = "first needle\nsecond needle\n";
    fs::write(root.join("rules.md"), body)?;
    fs::write(
        root.join(&specs).join("boot/STATIC.md"),
        format!("<!-- vibe:static host — rules.md -->\n{body}"),
    )?;
    vibe_workspace::specmap_authority::publish(
        &vibe_workspace::Workspace::load(&root)?,
        &root,
        &BTreeMap::from([(".".into(), Vec::new())]),
    )?;

    let name = WhereContextMcpTool.descriptor().name;
    assert_eq!(name, "where_context");
    let tool = default_tools()
        .into_iter()
        .find(|t| t.descriptor().name == name)
        .expect("registered where_context");
    let schema = tool.descriptor().input_schema;
    assert_eq!(schema["required"], json!(["query"]));
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["properties"]["query"]["type"], "string");
    let bounds = &schema["properties"]["limit"];
    assert_eq!(bounds["type"], "integer");
    assert_eq!(bounds["minimum"], 1);
    assert_eq!(bounds["maximum"], 256);
    assert_eq!(bounds["default"], 50);

    let check = |query: &str, limit: Option<u16>| -> anyhow::Result<Value> {
        let mut args = json!({"query":query});
        if let Some(limit) = limit {
            args["limit"] = json!(limit);
        }
        let out = tool.run(&args, &ctx)?;
        let expected = inspect(
            &root,
            query,
            limit.unwrap_or(DEFAULT_LIMIT),
            &HostCodePositions,
        )?;
        assert!(!out.is_error());
        assert_eq!(*out, serde_json::to_value(expected)?);
        Ok(out.structured().clone())
    };
    let phrase = check("needle", Some(1))?;
    assert_eq!(phrase["total_matching"], 2);
    assert_eq!(phrase["hits"].as_array().unwrap().len(), 1);
    assert_eq!(phrase["state"], "ambiguous");
    assert_eq!(phrase["truncated"], true);
    let full = check("needle", Some(256))?;
    assert_eq!(full["hits"][0]["snippet"], "first needle");
    assert_eq!(full["hits"][1]["snippet"], "second needle");
    assert_eq!(
        check("crates/x/src/lib.rs:2", None)?["hits"][0]["spec_uri"],
        uri
    );
    assert_eq!(check("missing:4", None)?["state"], "not-found");
    for args in [
        json!({}),
        json!({"query":"needle","path":"elsewhere"}),
        json!({"query":"needle","limit":257}),
        json!({"query":"needle","limit":0}),
        json!({"query":"needle","limit":null}),
        json!({"query":"needle","limit":1.5}),
        json!({"query":"needle","limit":"1"}),
    ] {
        assert!(
            matches!(tool.run(&args, &ctx), Err(ToolError::InvalidArguments(_))),
            "{args}"
        );
    }
    Ok(())
}

#[path = "tools_oracle/select_and_list.rs"]
mod select_and_list;

// --- agentic_explain (PROP-018 §2.8 dual transport) ----------------------

#[test]
fn agentic_explain_cell_returns_inline_instruction() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let out = AgenticExplainMcpTool.run(&json!({}), &ctx).unwrap();
    assert_eq!(out["source"], "agentic explain");
    assert_eq!(out["delivery"], "inline");
    let instruction = out["instruction"].as_str().unwrap();
    assert!(instruction.contains("three"));
    assert!(instruction.contains("vibe.toml"));
    // The MCP transport returns the intent inline and writes no mailbox
    // file (PROP-018 §2.8) — that is the CLI one-shot path's job.
    assert!(!ctx.project_root.join(".vibe/agentic/command.md").exists());
}

// --- query_package -------------------------------------------------------

#[test]
fn query_package_cell_returns_full_entry() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let out = QueryPackageMcpTool
        .run(&json!({ "name": "org.vibevm/wal" }), &ctx)
        .unwrap();
    assert_eq!(out["kind"], "flow");
    assert_eq!(out["name"], "wal");
    assert_eq!(out["version"], "0.1.0");
    assert_eq!(out["content_hash"], "sha256:deadbeef");
    assert_eq!(out["describes"], "pkg:cargo/sqlx@0.8.0");
    assert_eq!(out["language"], "ru");
    let subs: Vec<&str> = out["subskills_active"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["path"].as_str().unwrap())
        .collect();
    assert!(subs.contains(&"stack/rust"));
    assert!(subs.contains(&"sqlx/v08"));
}

#[test]
fn query_package_cell_unknown_is_not_found() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let err = QueryPackageMcpTool
        .run(&json!({ "name": "org.vibevm/nope" }), &ctx)
        .unwrap_err();
    assert!(err.to_string().contains("not in lockfile"));
}

#[test]
fn query_package_cell_invalid_pkgref_errors() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let err = QueryPackageMcpTool
        .run(&json!({ "name": "no-group" }), &ctx)
        .unwrap_err();
    // bare short name → must be group-qualified
    assert!(err.to_string().contains("invalid arguments"));
}

// --- read_subskill -------------------------------------------------------

#[test]
fn read_subskill_cell_returns_paths_and_content() {
    let (dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let p = dir
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("flows/wal/PROTOCOL.md");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "Russian-localised PROTOCOL bytes here.").unwrap();
    let b = dir
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("boot/10-flow-wal.md");
    std::fs::create_dir_all(b.parent().unwrap()).unwrap();
    std::fs::write(&b, "boot snippet bytes here.").unwrap();

    let out = ReadSubskillMcpTool
        .run(
            &json!({ "package": "org.vibevm/wal", "subskill_path": "stack/rust" }),
            &ctx,
        )
        .unwrap();
    let content = out["content"].as_str().unwrap();
    assert!(content.contains("PROTOCOL bytes"));
    assert!(content.contains("boot snippet bytes"));
    let paths: Vec<&str> = out["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert!(paths.iter().any(|p| p.ends_with("PROTOCOL.md")));
}

#[test]
fn read_subskill_cell_unknown_subskill_errors() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let err = ReadSubskillMcpTool
        .run(
            &json!({ "package": "org.vibevm/wal", "subskill_path": "made/up" }),
            &ctx,
        )
        .unwrap_err();
    assert!(err.to_string().contains("not active"));
}

// --- materialise_subskill ------------------------------------------------

#[test]
fn materialise_subskill_cell_copies_lazy_pull_content() {
    let (dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let cache_root = ctx
        .store_root
        .join("org.vibevm")
        .join("wal")
        .join("v0.1.0")
        .join("subskills/sqlx/v08")
        .join(vibe_core::layout::current_specs_root())
        .join("flows/wal");
    std::fs::create_dir_all(&cache_root).unwrap();
    std::fs::write(
        cache_root.join("SQLX-NOTES.md"),
        "sqlx 0.8.x specific notes",
    )
    .unwrap();

    let read = ReadSubskillMcpTool
        .run(
            &json!({ "package": "org.vibevm/wal", "subskill_path": "sqlx/v08" }),
            &ctx,
        )
        .unwrap();
    assert!(
        read["content"]
            .as_str()
            .unwrap()
            .contains("sqlx 0.8.x specific notes")
    );
    let out = MaterialiseSubskillMcpTool
        .run(
            &json!({ "package": "org.vibevm/wal", "subskill_path": "sqlx/v08" }),
            &ctx,
        )
        .unwrap();
    assert_eq!(out["status"], "materialised");
    let written: Vec<&str> = out["written"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert!(written.contains(&"vibevm/vibespecs/flows/wal/SQLX-NOTES.md"));
    let materialised = dir
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("flows/wal/SQLX-NOTES.md");
    assert!(materialised.is_file());
    assert!(
        std::fs::read_to_string(&materialised)
            .unwrap()
            .contains("sqlx 0.8.x")
    );
}

#[test]
fn materialise_subskill_cell_no_op_for_non_lazy_pull() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let out = MaterialiseSubskillMcpTool
        .run(
            &json!({ "package": "org.vibevm/wal", "subskill_path": "stack/rust" }),
            &ctx,
        )
        .unwrap();
    assert_eq!(out["status"], "no-op");
}

#[test]
fn materialise_subskill_cell_refuses_overwrite_without_force() {
    let (dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let cache_root = ctx
        .store_root
        .join("org.vibevm")
        .join("wal")
        .join("v0.1.0")
        .join("subskills/sqlx/v08")
        .join(vibe_core::layout::current_specs_root())
        .join("flows/wal");
    std::fs::create_dir_all(&cache_root).unwrap();
    std::fs::write(cache_root.join("SQLX-NOTES.md"), "from-cache").unwrap();
    let target_dir = dir
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("flows/wal");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::write(target_dir.join("SQLX-NOTES.md"), "user-edit").unwrap();

    let out = MaterialiseSubskillMcpTool
        .run(
            &json!({ "package": "org.vibevm/wal", "subskill_path": "sqlx/v08" }),
            &ctx,
        )
        .unwrap();
    assert_eq!(out["status"], "skipped");
    assert_eq!(
        std::fs::read_to_string(target_dir.join("SQLX-NOTES.md")).unwrap(),
        "user-edit",
        "user file must survive when force is unset"
    );
}

// --- end-to-end through the registered server ----------------------------

#[test]
fn dispatch_routes_tools_call_through_the_seam() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "query_package", "arguments": { "name": "org.vibevm/wal" } }
    })
    .to_string();
    let resp = dispatch_one(ctx, &req).unwrap();
    let v: Value = serde_json::from_str(&resp).unwrap();
    assert_eq!(v["result"]["isError"], false);
    assert_eq!(v["result"]["structuredContent"]["name"], "wal");
}

#[test]
fn dispatch_tools_list_includes_every_cell() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let req =
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }).to_string();
    let resp = dispatch_one(ctx, &req).unwrap();
    let v: Value = serde_json::from_str(&resp).unwrap();
    let names: Vec<&str> = v["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"query_package"));
    assert!(names.contains(&"read_subskill"));
    assert!(names.contains(&"materialise_subskill"));
    assert!(names.contains(&"agentic_explain"));
    assert!(names.contains(&"read_doc"));
}

// --- read_doc (PROP-057: the page an agent reads, by address) -----------

/// The documentation page reader answers from the checkout's own in-tree
/// packages, and says which projection, which language and which source
/// it gave back. Driving it here is also this cell's behaviour oracle:
/// without one the discipline gate says so (`cell-has-oracle`, R-040).
#[test]
fn read_doc_cell_returns_a_page_and_names_where_it_came_from() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("vibe.toml"),
        "[project]
name = \"host\"
group = \"com.example\"
version = \"1.0.0\"
",
    )
    .unwrap();
    let package = root.join("vibevm/vibepacks/com.example/thing-docs/v0.1.0");
    std::fs::create_dir_all(package.join("vibevm/vibespecs/model")).unwrap();
    std::fs::write(
        package.join("vibe.toml"),
        "[package]
name = \"thing-docs\"
group = \"com.example\"
kind = \"doc\"
         version = \"0.1.0\"
title = \"Thing\"
abstract = \"What it covers.\"
         [i18n]
canonical = \"en\"
         [[documents]]
package = \"com.example/thing\"
version = \"^1.0\"
",
    )
    .unwrap();
    std::fs::write(
        package.join("vibevm/vibespecs/model/boot-lane.xml"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
         <spec xmlns=\"https://vibevm.org/spec/1\">
             <title id=\"root\">Boot lane</title>
             <p>The boot lane is what a session reads first.</p>
         </spec>
",
    )
    .unwrap();
    let ctx = ServerContext::with_store_root(root.to_path_buf(), root.join("store"));

    let out = ReadDocMcpTool
        .run(
            &json!({ "address": "spec://com.example/thing-docs/model/boot-lane" }),
            &ctx,
        )
        .unwrap();
    assert_eq!(out["format"], "md");
    assert_eq!(out["lang"], "en");
    assert_eq!(out["source"], "in-tree");
    // The block numbers a citation uses travel in the projection, so
    // `#p01` means one block on the website and here.
    let page = out["page"].as_str().unwrap_or_default();
    assert!(page.contains("[p01]"), "{page}");
}

const IDLE: &str = "spec://org.example/demo/common/SESSION#Idle";
const LEAST: &str = "spec://org.example/demo/common/SESSION#Least";

fn units_project() -> (tempfile::TempDir, ServerContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        "[project]\ngroup = \"org.example\"\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let common = dir
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("common");
    std::fs::create_dir_all(&common).unwrap();
    std::fs::write(common.join("SESSION.xml"), UNITS_SESSION).unwrap();
    let ctx = ServerContext::new(dir.path().to_path_buf());
    (dir, ctx)
}

#[test]
fn units_query_cell_answers_through_the_shared_library() {
    let (_dir, ctx) = units_project();
    let out = UnitsQueryMcpTool.run(&json!({}), &ctx).unwrap();
    assert!(!out.is_error());
    let report = out.structured();
    assert_eq!(report["protocol"], "vibe-units-report/1");
    let rows = report["units"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["address"], IDLE);
    assert_eq!(rows[1]["address"], LEAST);
    assert!(out.text().starts_with("units 1: units=2 truncated=false\n"));
    let out = UnitsQueryMcpTool
        .run(&json!({"kind":"principle"}), &ctx)
        .unwrap();
    let report = out.structured();
    assert_eq!(report["units"].as_array().unwrap().len(), 1);
    assert_eq!(report["units"][0]["address"], LEAST);
    assert_eq!(report["query"]["kind"], "principle");
}

#[test]
fn units_query_cell_refuses_bad_arguments_before_reading() {
    let (dir, ctx) = units_project();
    for args in [
        json!({"path":"."}),
        json!({"kind":"requirement"}),
        json!({"space":"draft"}),
        json!({"limit":0}),
        json!({"address_prefix":"org.example/demo"}),
        json!(7),
        json!([]),
    ] {
        assert!(
            matches!(
                UnitsQueryMcpTool.run(&args, &ctx),
                Err(ToolError::InvalidArguments(_))
            ),
            "{args}"
        );
    }
    assert!(!dir.path().join(".vibe").exists());
}

#[test]
fn units_query_is_served_by_default_tools() {
    assert!(
        default_tools()
            .iter()
            .any(|tool| tool.descriptor().name == "units_query")
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-STATUS-MCP")]
fn process_status_matches_cli_report_bytes() {
    use std::{fs, path::Path, process::Command};
    use vibe_mcp::tools::ProcessStatusMcpTool;

    let descriptor = ProcessStatusMcpTool.descriptor();
    assert!(
        default_tools()
            .iter()
            .any(|t| t.descriptor().name == descriptor.name)
    );
    assert_eq!(descriptor.input_schema["additionalProperties"], false);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let call = |arguments: Value| {
        let req = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call",
            "params":{"name":"process_status", "arguments":arguments}});
        let response = dispatch_one(ServerContext::new(root), &req.to_string()).unwrap();
        serde_json::from_str::<Value>(&response).unwrap()["result"].clone()
    };
    for (args, field) in [
        (json!({"change":"001-desk", "extra":1}), "extra"),
        (json!({}), "change"),
        (
            json!({"change":"001-desk", "with_gates":null}),
            "with_gates",
        ),
        (
            json!({"change":"001-desk", "with_gates":"false"}),
            "with_gates",
        ),
    ] {
        let refused = call(args);
        assert_eq!(refused["isError"], true);
        let text = refused["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("invalid arguments") && text.contains(field),
            "{text}"
        );
    }

    let cli = |change: &str, with_gates: bool| {
        let mut cmd = Command::new(env!("CARGO"));
        cmd.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
            .args([
                "run", "--quiet", "-p", "vibe-cli", "--bin", "vibe", "--", "--json", "process",
                "status", "--change", change, "--path",
            ])
            .arg(root);
        if with_gates {
            cmd.arg("--with-gates");
        }
        cmd.output().unwrap()
    };
    fs::create_dir_all(root.join("specs/001-desk")).unwrap();
    let source = "[[project.sources]]\ndirectory='.'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='speckit'\nedition='1.4'\nmount='specs'\n";
    for authored in [false, true] {
        let selection = if authored {
            let processes = root.join("vibevm/vibespecs/processes");
            fs::create_dir_all(&processes).unwrap();
            fs::write(processes.join("desk.toml"), "schema=1\nname='desk'\n[[artifact]]\nid='spec'\npatterns=['spec.md']\n[[gate]]\nid='review'\nkind='review-recorded'\npattern='review.md'\n").unwrap();
            "process='desk'\n"
        } else {
            ""
        };
        fs::write(
            root.join("vibe.toml"),
            format!("[project]\nname='desk'\nversion='1.0.0'\n{selection}{source}"),
        )
        .unwrap();
        for gates in [None, Some(false), Some(true)] {
            let mut args = json!({"change":"001-desk"});
            if let Some(flag) = gates {
                args["with_gates"] = json!(flag);
            }
            let result = call(args);
            let out = cli("001-desk", gates.unwrap_or(false));
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(result["isError"], false, "{result}");
            assert!(out.stdout.ends_with(b"\n"));
            assert_eq!(
                result["content"][0]["text"].as_str().unwrap().as_bytes(),
                out.stdout
            );
            let report: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(result["structuredContent"], report);
            let protocol = if authored || gates == Some(true) {
                "vibe-process-status/2"
            } else {
                "vibe-process-status/1"
            };
            assert_eq!(report["protocol"], protocol);
            if authored {
                assert_eq!(report["gates"][0]["id"], "review");
            }
        }
    }
    let refused = call(json!({"change":"unknown"}));
    assert_eq!(refused["isError"], true);
    assert!(
        refused["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("unknown")
    );
    let refused = cli("unknown", false);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("unknown"));
}

const UNITS_SESSION: &str = r#"<spec xmlns="https://vibevm.org/spec/1">
  <Idle title="Idle" kind="req" key="Idle timeout">
    <p>The system SHALL end an idle session.</p>
  </Idle>
  <Least title="Least" kind="principle">
    <p>Grant only what a task needs.</p>
  </Least>
</spec>
"#;
