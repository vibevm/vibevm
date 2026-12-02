//! Select and list_tools integration oracles.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools");
use super::*;

// --- select (А5b: the traversal level over the same shared library) ------

/// The `select` cell answers through the SAME library the CLI drives — the
/// grammar, the walk and the rendering all live in `vibe_trace::select`, and
/// the tool only passes a string through. Driving it here is also this cell's
/// behaviour oracle: without it the cell has no integration test in its crate
/// and the discipline gate says so (`cell-has-oracle`, R-040).
#[test]
fn select_cell_answers_through_the_shared_library() {
    let (_dir, ctx) = project_with_specmap();
    let out = SelectMcpTool
        .run(&json!({"where": "kind:fn"}), &ctx)
        .unwrap();
    let results = out["results"].as_array().expect("results array");
    assert!(!results.is_empty(), "the fixture plants `fn`s");
    // The envelope states the grammar it was parsed under and echoes the query,
    // so a consumer can branch on the version without asking for it.
    assert_eq!(out["grammar"], 1);
    assert_eq!(out["query"], "kind:fn");
    // Seeds are reported at hop 0 — the distance is what separates what was
    // asked for from what a walk would have dragged in.
    assert!(results.iter().all(|r| r["depth"] == 0));
    assert_eq!(out["count"], results.len());
    assert_eq!(out["truncated"], false);
}

/// `depth` expands the seed set and keeps the seeds, and every hit carries the
/// hop it was reached at. The fixture's spec unit is the seed; whatever the
/// walk adds arrives at a strictly greater depth.
#[test]
fn select_cell_depth_keeps_the_seed_and_reports_the_hop() {
    let (_dir, ctx) = project_with_specmap();
    let out = SelectMcpTool
        .run(&json!({"where": "uri:spec://demo/D#req-r depth:1"}), &ctx)
        .unwrap();
    let results = out["results"].as_array().expect("results array");
    let seeds: Vec<&Value> = results.iter().filter(|r| r["depth"] == 0).collect();
    assert_eq!(seeds.len(), 1, "the seed stays in the answer: {results:?}");
    assert_eq!(seeds[0]["uri"], "spec://demo/D#req-r");
    assert!(
        results.iter().all(|r| r["depth"].as_u64().unwrap() <= 1),
        "nothing is reached beyond the requested depth: {results:?}"
    );
}

/// A query the grammar cannot read is an ARGUMENT error naming the offending
/// token — never a silent fall-through to "everything", and never a map build.
#[test]
fn select_cell_refuses_an_unreadable_query_by_naming_the_token() {
    let (_dir, ctx) = project_with_specmap();
    let err = SelectMcpTool
        .run(&json!({"where": "kind:fn frobnicate:x"}), &ctx)
        .expect_err("an unknown predicate is refused");
    let msg = format!("{err}");
    assert!(msg.contains("frobnicate:x"), "names the token: {msg}");
    assert!(msg.contains("lacks:"), "lists what was expected: {msg}");

    let empty = SelectMcpTool
        .run(&json!({"where": "   "}), &ctx)
        .expect_err("an empty query is refused rather than read as everything");
    assert!(format!("{empty}").contains("empty"));
}

// --- list_tools (В3: the registry surface over the shared library) -------

/// The cell returns a JSON array, and an empty project is an empty array
/// rather than an error — "nothing is installed" is an answer, and a
/// surface that failed here would be useless in a fresh tree.
#[test]
fn list_tools_cell_returns_an_array_and_tolerates_an_empty_project() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let out = ListToolsMcpTool.run(&json!({}), &ctx).unwrap();
    let arr = out.as_array().expect("an array");
    // The fixture's package declares no `[[binary]]`, so the registry is
    // legitimately empty — and empty is a value, not a failure.
    assert!(arr.is_empty(), "fixture declares no tools: {out:?}");
}

/// End-to-end through the registered server, so the tool is reachable by
/// the name the skill template teaches — not merely constructible.
#[test]
fn list_tools_is_reachable_through_the_dispatcher() {
    let (_dir, ctx) = project_with_locked(&LOCKFILE_FIXTURE);
    let reply = dispatch_one(
        ctx,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": "list_tools", "arguments": {}}
        })
        .to_string(),
    )
    .expect("a reply");
    let v: Value = serde_json::from_str(&reply).expect("json");
    assert!(v["error"].is_null(), "dispatch errored: {v}");
}

/// The descriptor takes no arguments and says so — an agent reading the
/// schema must not have to guess whether something is required.
#[test]
fn list_tools_declares_no_arguments() {
    let d = ListToolsMcpTool.descriptor();
    assert_eq!(d.input_schema["type"], "object");
    assert!(d.input_schema.get("required").is_none());
    assert_eq!(d.input_schema["additionalProperties"], false);
}
