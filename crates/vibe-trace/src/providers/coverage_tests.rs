//! Coverage adapter fixtures: live inputs, acquisition failures, and edge identity.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR");
use super::*;
use serde_json::json;
use std::fs;
use vibe_requirements::coverage::provider::MapState;

const CONFIG: &str = "namespace = \"org.example/demo\"\nscan_roots = [\"crates/*\"]\nspec_roots = [\"vibevm/vibespecs\"]\n";
const URI: &str = "spec://org.example/demo/D#Rule";
const SOURCE: &str = "crates/x/src/lib.rs";

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
fn coverage_adapter_reads_live_xml_and_markdown_not_persisted_map() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let docs = root.join("vibevm/vibespecs");
    fs::create_dir_all(&docs).unwrap();
    fs::create_dir_all(root.join("crates/x/src")).unwrap();
    fs::write(root.join("specmap.toml"), CONFIG).unwrap();
    fs::write(
        root.join("specmap.json"),
        r#"{"schema":3,"spec_units":[],"code_items":[],"edges":[],"suspects":[],"warnings":[]}"#,
    )
    .unwrap();
    let snapshot = || HostTraceCoverage.snapshot(root);
    let empty = snapshot().unwrap();
    assert!(empty.addresses.is_empty() && empty.items.is_empty() && empty.edges.is_empty());

    fs::write(
        root.join(SOURCE),
        format!(
            "#[spec(implements = \"{URI}\")]\nfn f() {{}}\n#[verifies(\"{URI}\")]\nfn t() {{}}\n"
        ),
    )
    .unwrap();
    let dangling = snapshot().unwrap();
    assert!(dangling.addresses.is_empty());
    assert_eq!(dangling.edges.len(), 2);
    fs::write(docs.join("D.xml"), r#"<spec xmlns="https://vibevm.org/spec/1"><section id="Rule" title="Rule" kind="req"/></spec>"#).unwrap();
    let xml = snapshot().unwrap();
    assert_eq!(xml.addresses, [URI.into()].into());
    assert_eq!((xml.state, &xml.head), (MapState::Unknown, &None));
    assert_eq!(xml.items.len(), 2);
    assert_eq!(xml.edges.len(), 2);
    for (i, (verb, symbol, line)) in [("implements", "x::f", 1), ("verifies", "x::t", 3)]
        .into_iter()
        .enumerate()
    {
        let mapped = &xml.edges[i];
        let e = &mapped.edge;
        assert_eq!((mapped.address.as_str(), mapped.item), (URI, Some(i)));
        assert_eq!(
            (
                e.verb.as_str(),
                e.symbol.as_str(),
                e.file.as_str(),
                e.line,
                e.crate_name.as_str()
            ),
            (verb, symbol, SOURCE, line, "x")
        );
        let c = &xml.items[i];
        assert_eq!(
            (
                c.crate_name.as_str(),
                c.symbol.as_str(),
                c.file.as_str(),
                c.line
            ),
            ("x", symbol, SOURCE, line)
        );
    }
    fs::remove_file(docs.join("D.xml")).unwrap();
    fs::write(docs.join("D.md"), "## Rule {#Rule kind=req}\n").unwrap();
    assert_eq!(snapshot().unwrap(), xml);

    // Invalid UTF-8 deterministically fails the actual read, including when
    // running as root. The sorted Rust walk has already consumed lib.rs.
    let late = root.join("crates/x/src/z.rs");
    fs::write(&late, [0xff]).unwrap();
    let failure = snapshot().unwrap_err().to_string();
    assert!(failure.contains("z.rs"), "{failure}");
    fs::remove_file(late).unwrap();

    let slot = root.join("vibevm/vibepacks/org.demo/pages/v1");
    fs::create_dir_all(&slot).unwrap();
    let manifest = slot.join("vibe.toml");
    fs::write(&manifest, [0xff]).unwrap();
    let failure = snapshot().unwrap_err().to_string();
    assert!(failure.contains("vibe.toml"), "{failure}");
    fs::write(
        &manifest,
        "[package]\ngroup='org.demo'\nname='pages'\nkind='doc'\nversion='1.0.0'\ntitle='Pages'\nabstract='Coverage fixture.'\n[[documents]]\npackage='org.example/demo'\nversion='^1'\n",
    )
    .unwrap();
    let (_, witness) = crate::docscan::observed_host_map(root).unwrap();
    assert!(witness.incomplete);
    assert!(witness.blobs.iter().any(|b| root.join(&b.path) == manifest));
    assert!(
        witness
            .directories
            .iter()
            .any(|p| root.join(p) == slot.parent().unwrap())
    );
    fs::write(slot.join("vibevm"), "not a directory").unwrap();
    let failure = snapshot().unwrap_err().to_string();
    assert!(failure.contains("vibespecs"), "{failure}");

    fs::write(root.join("specmap.toml"), "not = [").unwrap();
    let failure = snapshot().unwrap_err().to_string();
    assert!(failure.contains("specmap.toml"), "{failure}");
    assert!(HostTraceCoverage.snapshot(&root.join("missing")).is_err());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
fn coverage_adapter_reads_live_xml_and_markdown_not_persisted_map_file_binding() {
    let item = |file, line, krate| json!({"crate_name":krate,"file":file,"item_kind":"fn","line":line,"symbol":"same"});
    let edge = |file, verb| json!({"file":file,"from_symbol":"same","line":2,"provenance":"authored","uri":URI,"verb":verb});
    let map = json!({"schema":3,"spec_units":[],"suspects":[],"warnings":[],
        "code_items":[item("a/lib.rs",7,"first"),item("b/lib.rs",8,"second"),item("b/lib.rs",9,"third")],
        "edges":[edge("./a\\lib.rs","verifies"),edge("b/lib.rs","implements"),edge("c/lib.rs","verifies"),edge("a/lib.rs","documents")]});
    let result = coverage::project(serde_json::from_value(map).unwrap());
    assert_eq!(result.items.len(), 3);
    let bindings: Vec<_> = result
        .edges
        .iter()
        .map(|e| (e.item, e.edge.crate_name.as_str(), e.edge.file.as_str()))
        .collect();
    assert_eq!(
        bindings,
        [
            (Some(0), "first", "./a\\lib.rs"),
            (None, "", "b/lib.rs"),
            (None, "", "c/lib.rs")
        ]
    );
}
