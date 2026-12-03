//! A3 adapter host/current oracles: config matrix, namespace gate,
//! in-memory build, member/origin path prefixing.

use std::fs;
use std::path::Path;

use vibe_requirements::{ProviderOutcome, ProviderSource, RelationProvider, RelationRequest};
use vibe_wire::generated::requirements_report::RequirementSourceKind;

use crate::SpecmapRelationProvider;

fn provider_source<'a>(
    kind: RequirementSourceKind,
    package: &'a str,
    root: Option<&'a Path>,
    hash: Option<&'a str>,
) -> ProviderSource<'a> {
    ProviderSource {
        kind,
        package,
        root,
        expected_content_hash: hash,
    }
}

fn request<'a>(
    workspace_root: &'a Path,
    sources: &'a [ProviderSource<'a>],
    addresses: &'a [String],
) -> RelationRequest<'a> {
    RelationRequest {
        selected_root: workspace_root,
        workspace_root,
        sources,
        addresses,
    }
}

fn answer_of<'a>(
    answer: &'a [(String, vibe_requirements::ProviderOutcome)],
    package: &str,
) -> &'a vibe_requirements::ProviderOutcome {
    &answer
        .iter()
        .find(|(name, _)| name == package)
        .unwrap_or_else(|| panic!("no outcome for {package}: {answer:?}"))
        .1
}

/// A host tree with `specmap.toml` (namespace `ns`), one spec doc, and
/// one `#[verifies]` code file; returns the minted address.
fn host_tree(root: &Path, ns: &str) -> String {
    fs::create_dir_all(root).unwrap();
    fs::write(
        root.join("specmap.toml"),
        format!(
            "namespace = \"{ns}\"
scan_roots = [\"crates/*\"]
spec_roots = [\"{}\"]
",
            vibe_core::layout::current_specs_root()
                .to_string_lossy()
                .replace('\\', "/")
        ),
    )
    .unwrap();
    let specs = root.join(vibe_core::layout::current_specs_root());
    fs::create_dir_all(&specs).unwrap();
    fs::write(
        specs.join("D.md"),
        "## The rule {#req-r}
`req r1`

It MUST hold.
",
    )
    .unwrap();
    let src = root.join("crates/x/src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("lib.rs"),
        format!(
            "#[verifies(\"spec://{ns}/D#req-r\")]
fn t() {{}}
"
        ),
    )
    .unwrap();
    format!("spec://{ns}/D#req-r")
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-090#READER-PARITY")]
fn specdoc5_host_heading_edge() {
    let canonical: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../vibevm/vibepacks/org.vibevm.ai-native/",
        "core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/mdspec/lines.rs"
    ));
    let vendor: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../vibevm/vibepacks/org.vibevm.ai-native/",
        "rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap/src/mdspec/lines.rs"
    ));
    assert!(
        canonical == vendor,
        "canonical and host heading scanners differ"
    );

    let md = tempfile::tempdir().unwrap();
    let xml = tempfile::tempdir().unwrap();
    let target = host_tree(md.path(), "org.example/demo");
    host_tree(xml.path(), "org.example/demo");
    let specs = vibe_core::layout::current_specs_root();
    let md_file = md.path().join(&specs).join("D.md");
    let xml_dir = xml.path().join(&specs);
    fs::remove_file(xml_dir.join("D.md")).unwrap();
    fs::write(
        xml_dir.join("D.xml"),
        r##"<spec xmlns="https://vibevm.org/spec/1">
  <section id="req-r" title="Rule" kind="req" key="Pay &quot;Q&quot; {#trap}" label="a:b c:d">
    <fence lang="md">```
## Fake {#Fake kind=req}
@status:spec/void ref="#Missing"
~~~</fence>
  </section>
  <section id="End" title="End" kind="req"/>
</spec>
"##,
    )
    .unwrap();

    let scan = |root: &Path| {
        let cfg = specmap_core::config::Config::load(root)
            .unwrap()
            .expect("host_tree wrote specmap.toml");
        let map = crate::docscan::host_map(root, &cfg);
        for w in &map.warnings {
            assert_ne!(w.code, "invalid-anchor", "{}", w.message);
        }
        let mut units: Vec<_> = map
            .specUnits
            .into_iter()
            .map(|u| (u.uri, u.heading))
            .collect();
        units.sort();
        let edges: Vec<_> = map
            .edges
            .into_iter()
            .filter(|e| matches!(e.verb, specmap_core::generated::specmap::EdgeVerb::Verifies))
            .map(|e| (e.uri, e.fromSymbol))
            .collect();
        (units, edges)
    };
    let twin = scan(xml.path());
    assert_eq!(
        twin.0,
        [
            ("spec://org.example/demo/D#End".into(), "End".into()),
            (target.clone(), "Rule".into())
        ]
    );
    assert_eq!(twin.1, [(target, "x::t".into())]);

    for fence in [
        r##"````md
```
## Fake {#Fake kind=req}
@status:spec/void ref="#Missing"
~~~
````"##,
        r##"~~~~md
~~~
## Short {#Short kind=req}
````
## Mismatch {#Mismatch kind=req}
~~~~not-a-close
## Before {#Before kind=req}
@status:spec/void ref="#Missing"
## After {#After kind=req}
~~~~~"##,
    ] {
        fs::write(
            &md_file,
            format!(
                r#"## Rule {{#req-r key="Pay \"Q\" {{#trap}}" label="a:b" kind=req label="c:d"}}

{fence}
## End {{#End kind=req}}
"#
            ),
        )
        .unwrap();
        assert_eq!(scan(md.path()), twin, "fence sample:\n{fence}");
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-090#READER-PARITY")]
fn specdoc5_host_twin_contract() {
    use serde_json::json;
    use specmap_core::generated::specmap::EdgeVerb;

    const OLD: &str = "spec://org.example/demo/D#req-r";
    const NEW: &str = "spec://org.example/demo/D#New";
    let md = tempfile::tempdir().unwrap();
    let xml = tempfile::tempdir().unwrap();
    for root in [&md, &xml] {
        host_tree(root.path(), "org.example/demo");
    }
    let specs = vibe_core::layout::current_specs_root();
    fs::write(
        md.path().join(&specs).join("D.md"),
        r##"## Old {#req-r kind=req key="Old \"rule\" {#trap}" label="a:b" label="a:b"}
@status:spec/void ref="#New"
@relates:references spec://org.example/demo/D#New

## Gone {#Gone key="gone"}
@status:impl/void

## Away {#Away}
@status:impl/void ref="spec://org.example/elsewhere/D#Far"

## New {#New kind=req}

```md
## Fake {#Fake}
@status:spec/void
```
"##,
    )
    .unwrap();
    let xml_dir = xml.path().join(specs);
    fs::remove_file(xml_dir.join("D.md")).unwrap();
    fs::write(
        xml_dir.join("D.xml"),
        r##"<spec xmlns="https://vibevm.org/spec/1">
  <req-r title="Old" kind="req" key="Old &quot;rule&quot; {#trap}" label="a:b a:b">
    <status stage="spec" state="void" ref="#New"/>
    <relates verb="references" ref="spec://org.example/demo/D#New"/>
  </req-r>
  <Gone title="Gone" key="gone"><status stage="impl" state="void"/></Gone>
  <Away title="Away"><status stage="impl" state="void" ref="spec://org.example/elsewhere/D#Far"/></Away>
  <New title="New" kind="req"><fence lang="md">## Fake {#Fake}
@status:spec/void</fence></New>
</spec>
"##,
    )
    .unwrap();

    for (form, root) in [("Markdown", md.path()), ("XML", xml.path())] {
        let cfg = specmap_core::config::Config::load(root).unwrap().unwrap();
        let map = crate::docscan::host_map(root, &cfg);
        for w in &map.warnings {
            assert!(
                !matches!(w.code.as_str(), "xml-dialect" | "invalid-anchor"),
                "{form}: {}",
                w.message
            );
        }
        let mut units: Vec<_> = map
            .specUnits
            .iter()
            .map(|u| (u.uri.as_str(), json!(u).get("tombstone").cloned()))
            .collect();
        units.sort_by_key(|(uri, _)| *uri);
        assert_eq!(
            units,
            [
                (
                    "spec://org.example/demo/D#Away",
                    Some(json!({"heir":"spec://org.example/elsewhere/D#Far"}))
                ),
                ("spec://org.example/demo/D#Gone", Some(json!({}))),
                (NEW, None),
                (OLD, Some(json!({"heir": NEW}))),
            ],
            "{form}"
        );
        let edges: Vec<_> = map
            .edges
            .iter()
            .filter(|e| matches!(e.verb, EdgeVerb::Verifies))
            .map(|e| (e.fromSymbol.as_str(), e.uri.as_str()))
            .collect();
        assert_eq!(edges, [("x::t", OLD)], "{form}");
        let warnings: Vec<_> = map
            .warnings
            .iter()
            .filter(|w| w.code == "code-edge-to-tombstone")
            .map(|w| {
                let edge = w
                    .edgeContext
                    .as_ref()
                    .expect("warning must identify the edge");
                (edge.uri.as_str(), edge.heir.as_deref().map(String::as_str))
            })
            .collect();
        assert_eq!(warnings, [(OLD, Some(NEW))], "{form}");
    }
}

#[test]
fn host_config_absent_malformed_and_namespace_mismatch_are_typed_losses() {
    let root = tempfile::TempDir::new().unwrap();
    let source = provider_source(
        RequirementSourceKind::Host,
        "org.example/demo",
        Some(root.path()),
        None,
    );
    let addresses: Vec<String> = Vec::new();

    // No specmap.toml at all.
    let answer = SpecmapRelationProvider
        .relations(&request(
            root.path(),
            std::slice::from_ref(&source),
            &addresses,
        ))
        .unwrap();
    assert!(matches!(
        answer_of(&answer, "org.example/demo"),
        ProviderOutcome::Unavailable { reason } if reason == "project-map-config-absent"
    ));

    // Malformed config.
    fs::write(root.path().join("specmap.toml"), "not [ valid toml\n").unwrap();
    let answer = SpecmapRelationProvider
        .relations(&request(
            root.path(),
            std::slice::from_ref(&source),
            &addresses,
        ))
        .unwrap();
    assert!(matches!(
        answer_of(&answer, "org.example/demo"),
        ProviderOutcome::Invalid { reason } if reason == "project-map-config-invalid"
    ));

    // A namespace that is not the host coordinate: never a false
    // zero-edge current.
    let address = host_tree(root.path(), "other/ns");
    let answer = SpecmapRelationProvider
        .relations(&request(
            root.path(),
            std::slice::from_ref(&source),
            &[address],
        ))
        .unwrap();
    assert!(matches!(
        answer_of(&answer, "org.example/demo"),
        ProviderOutcome::Unavailable { reason } if reason == "project-map-namespace-mismatch"
    ));
}

#[test]
fn host_success_builds_edges_in_memory_and_writes_no_specmap_json() {
    let root = tempfile::TempDir::new().unwrap();
    // The namespace IS the host coordinate.
    let specs = root.path().join(vibe_core::layout::current_specs_root());
    fs::create_dir_all(&specs).unwrap();
    fs::write(
        specs.join("D.md"),
        "## The rule {#req-r}\n`req r1`\n\nIt MUST hold.\n",
    )
    .unwrap();
    let src = root.path().join("crates/x/src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("lib.rs"),
        "#[verifies(\"spec://org.example/demo/D#req-r\")]\nfn t() {}\n",
    )
    .unwrap();
    fs::write(
        root.path().join("specmap.toml"),
        format!(
            "namespace = \"org.example/demo\"\nscan_roots = [\"crates/*\"]\nspec_roots = [\"{}\"]\n",
            vibe_core::layout::current_specs_root().to_string_lossy().replace('\\', "/")
        ),
    )
    .unwrap();
    let address = "spec://org.example/demo/D#req-r".to_string();
    let source = provider_source(
        RequirementSourceKind::Host,
        "org.example/demo",
        Some(root.path()),
        None,
    );

    // Zero requested addresses: honest zero-edge Available (Q14 shape).
    let empty: Vec<String> = Vec::new();
    let answer = SpecmapRelationProvider
        .relations(&request(root.path(), std::slice::from_ref(&source), &empty))
        .unwrap();
    assert!(matches!(
        answer_of(&answer, "org.example/demo"),
        ProviderOutcome::Available { edges } if edges.is_empty()
    ));

    let answer = SpecmapRelationProvider
        .relations(&request(
            root.path(),
            std::slice::from_ref(&source),
            std::slice::from_ref(&address),
        ))
        .unwrap();
    let ProviderOutcome::Available { edges } = answer_of(&answer, "org.example/demo") else {
        panic!("host success must be Available: {answer:?}")
    };
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].0, address);
    assert_eq!(edges[0].1.symbol, "x::t");
    assert_eq!(
        edges[0].1.verb,
        vibe_wire::generated::requirements_report::RequirementRelationVerb::Verifies
    );
    assert!(
        edges[0].1.file.ends_with("crates/x/src/lib.rs"),
        "{}",
        edges[0].1.file
    );
    assert!(
        !root.path().join("specmap.json").exists(),
        "nothing written"
    );
}

#[test]
fn a_selected_member_host_gets_its_prefix_and_an_outside_root_is_invalid() {
    let ws = tempfile::TempDir::new().unwrap();
    let member = ws.path().join("pkg");
    let address = host_tree(&member, "org.example/demo");
    let source = provider_source(
        RequirementSourceKind::Host,
        "org.example/demo",
        Some(&member),
        None,
    );
    let answer = SpecmapRelationProvider
        .relations(&request(ws.path(), &[source], &[address]))
        .unwrap();
    let ProviderOutcome::Available { edges } = answer_of(&answer, "org.example/demo") else {
        panic!("member host must be Available: {answer:?}")
    };
    assert!(edges[0].1.file.starts_with("pkg/"), "{}", edges[0].1.file);

    // A root outside the workspace is a typed invalid for that source.
    let elsewhere = tempfile::TempDir::new().unwrap();
    let _ = host_tree(elsewhere.path(), "org.example/demo");
    let source = provider_source(
        RequirementSourceKind::Host,
        "org.example/demo",
        Some(elsewhere.path()),
        None,
    );
    let answer = SpecmapRelationProvider
        .relations(&request(ws.path(), &[source], &[]))
        .unwrap();
    assert!(matches!(
        answer_of(&answer, "org.example/demo"),
        ProviderOutcome::Invalid { reason } if reason == "relation-root-outside-workspace"
    ));
}

#[test]
fn an_outside_root_refuses_before_any_source_io() {
    // C2's ordering proof: the outside root carries a MALFORMED config
    // (and the package variant a malformed record). Had the adapter
    // read first, the outcome would be config-invalid/record-loss —
    // it must be root-outside with zero source I/O.
    let ws = tempfile::TempDir::new().unwrap();
    let elsewhere = tempfile::TempDir::new().unwrap();
    fs::write(elsewhere.path().join("specmap.toml"), "not [ valid toml\n").unwrap();

    let source = provider_source(
        RequirementSourceKind::Host,
        "org.example/demo",
        Some(elsewhere.path()),
        None,
    );
    let answer = SpecmapRelationProvider
        .relations(&request(ws.path(), std::slice::from_ref(&source), &[]))
        .unwrap();
    assert!(matches!(
        answer_of(&answer, "org.example/demo"),
        ProviderOutcome::Invalid { reason } if reason == "relation-root-outside-workspace"
    ));

    // The package twin: an outside slot with a corrupted record still
    // answers root-outside, never slot-record-unavailable.
    let slot = elsewhere
        .path()
        .join("vibevm/vibedeps/org.example.pkg/1.0.0");
    fs::create_dir_all(&slot).unwrap();
    fs::write(slot.join(".vibe-slot.toml"), "schema = 9\n").unwrap();
    let source = provider_source(
        RequirementSourceKind::Package,
        "org.example/pkg",
        Some(&slot),
        Some("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
    );
    let answer = SpecmapRelationProvider
        .relations(&request(ws.path(), std::slice::from_ref(&source), &[]))
        .unwrap();
    assert!(matches!(
        answer_of(&answer, "org.example/pkg"),
        ProviderOutcome::Invalid { reason } if reason == "relation-root-outside-workspace"
    ));
}
