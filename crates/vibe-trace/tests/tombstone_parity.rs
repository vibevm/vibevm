//! Host inventory parity for Markdown and XML void sections.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TOMBSTONE-FIELD");

use std::fs;

use specmap_core::config::Config;
use vibe_trace::docscan::host_map;

// The outer Option is presence of the tombstone; the inner one is its heir.
fn inventory(file: &str, text: &str) -> Vec<(String, Option<Option<String>>)> {
    let root = tempfile::tempdir().unwrap();
    let specs = vibe_core::layout::current_specs_root();
    fs::write(
        root.path().join("specmap.toml"),
        format!(
            "namespace = \"org.acme/auth\"\nscan_roots = [\"crates/*\"]\nspec_roots = [\"{}\"]\n",
            specs.to_string_lossy().replace('\\', "/")
        ),
    )
    .unwrap();
    let dir = root.path().join(specs);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(file), text).unwrap();
    let cfg = Config::load(root.path()).unwrap().unwrap();
    let map = host_map(root.path(), &cfg);
    let mut rows: Vec<_> = map
        .specUnits
        .into_iter()
        .map(|u| (u.uri, u.tombstone.map(|t| t.heir.map(|h| *h))))
        .collect();
    rows.sort();
    rows
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TOMBSTONE-FIELD")]
fn host_xml_md_void_parity() {
    let md = r##"# D {#root}
## Old {#Old key="Old name"}
@status:spec/void ref="#New"
## Gone {#Gone}
<status stage="impl" state="void"/>
## New {#New kind=req}
```md
## Fake {#Fake}
@status:spec/void
```
"##;
    let xml = r##"<spec xmlns="https://vibevm.org/spec/1">
<title id="root">D</title>
<Old title="Old"><status stage="spec" state="void" ref="#New"/></Old>
<Gone title="Gone"><status stage="impl" state="void"/></Gone>
<New title="New"/>
</spec>"##;
    let external = "spec://org.other/pkg/B#Next";
    for (target, key, heir) in [
        ("#New", "Old name", "spec://org.acme/auth/D#New"),
        (external, "Old {#trap} name", external),
    ] {
        let md = md
            .replace("Old name", key)
            .replace("ref=\"#New\"", &format!("ref=\"{target}\""));
        let xml = xml.replace("#New", target);
        let rows = inventory("D.xml", &xml);
        let expected = [
            ("Gone", Some(None)),
            ("New", None),
            ("Old", Some(Some(heir.to_owned()))),
            ("root", None),
        ]
        .map(|(id, t)| (format!("spec://org.acme/auth/D#{id}"), t));
        assert_eq!(rows, expected);
        assert_eq!(inventory("D.md", &md), rows);
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TOMBSTONE-FIELD")]
fn host_xml_md_void_parity_status_ownership() {
    let md = r##"## Parent {#Parent}
### Child {#Child}

<status comment="state=void ref='#Wrong'" ref="#Real" state="void" stage="impl"/>
## Inline {#Inline}
@fact:Fact @status:spec/void
## Escaped {#Escaped}
\@status:spec/void
## Trailing {#Trailing}
<status stage="spec" state="void"/> is an example.
## Body {#Body}
First body line.
@status:spec/void
## Live {#Live}
@status:spec/done
@status:spec/void
"##;
    let rows = inventory("D.md", md);
    assert_eq!(rows.len(), 8);
    for (uri, tombstone) in rows {
        assert_eq!(
            tombstone,
            (uri == "spec://org.acme/auth/D#Child")
                .then(|| Some("spec://org.acme/auth/D#Real".into())),
            "{uri}"
        );
    }
}
