//! A tombstone warning identifies the referring edge without redirecting it.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TO-TOMBSTONE-REPORT");

use std::fs;

use serde_json::{json, to_value};
use specmap_core::config::Config;

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TO-TOMBSTONE-REPORT")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-NEVER-REDIRECTED")]
fn edges_keep_old_target() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let specs = vibe_core::layout::current_specs_root();
    fs::write(
        root.join("specmap.toml"),
        format!(
            "namespace = \"org.acme/auth\"\nscan_roots = [\"crates/*\"]\nspec_roots = [\"{}\"]\n",
            specs.to_string_lossy().replace('\\', "/")
        ),
    )?;
    fs::create_dir_all(root.join(&specs))?;
    fs::write(
        root.join(specs).join("D.xml"),
        r##"<spec xmlns="https://vibevm.org/spec/1">
<title id="root">D</title>
<Old title="Old"><status stage="spec" state="void" ref="#New"/></Old>
<Gone title="Gone"><status stage="impl" state="void"/></Gone>
<New title="New"/>
</spec>"##,
    )?;
    let file = "crates/x/src/lib.rs";
    fs::create_dir_all(root.join("crates/x/src"))?;
    fs::write(
        root.join(file),
        r#"#[spec(implements = "spec://org.acme/auth/D#Old")]
fn old() {}
#[spec(implements = "spec://org.acme/auth/D#Gone")]
fn gone() {}
#[spec(implements = "spec://org.acme/auth/D#New")]
fn new() {}
#[spec(implements = "spec://org.acme/auth/D#Old")]
fn again() {}
"#,
    )?;

    let cfg = Config::load(root)?.expect("fixture has specmap.toml");
    let map = vibe_trace::docscan::host_map(root, &cfg);
    let old = "spec://org.acme/auth/D#Old";
    let gone = "spec://org.acme/auth/D#Gone";
    let new = "spec://org.acme/auth/D#New";
    let edges: Vec<_> = map
        .edges
        .iter()
        .map(|e| (e.fromSymbol.as_str(), e.uri.as_str()))
        .collect();
    assert_eq!(
        edges,
        [
            ("x::again", old),
            ("x::gone", gone),
            ("x::new", new),
            ("x::old", old)
        ]
    );

    let warnings: Vec<_> = map
        .warnings
        .iter()
        .filter(|w| w.code == "code-edge-to-tombstone")
        .collect();
    assert_eq!(warnings.len(), 3);
    for (warning, (symbol, line, uri, heir)) in warnings.into_iter().zip([
        ("x::old", 1, old, Some(new)),
        ("x::gone", 3, gone, None),
        ("x::again", 7, old, Some(new)),
    ]) {
        assert_eq!((warning.file.as_str(), warning.line), (file, line));
        assert_eq!(
            warning.message,
            format!("code edge from {symbol} targets tombstone {uri}")
        );
        let mut context = json!({"symbol": symbol, "uri": uri});
        if let Some(heir) = heir {
            context["heir"] = json!(heir);
        }
        assert_eq!(to_value(&warning.edgeContext)?, context);
    }
    Ok(())
}
