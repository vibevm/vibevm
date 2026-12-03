//! The check report distinguishes the old code target from its suggested heir.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#VIBE-CHECK-SURFACES-CODE-EDGES");

use std::fs;

use serde_json::{Value, json};
use vibe_test_support::UserScratch;

const XML: &str = r##"<spec xmlns="https://vibevm.org/spec/1">
<title id="root">D</title>
<New title="New"><relates verb="references" ref="spec://org.acme/auth/D#Old"/></New>
<Old title="Old"><status stage="spec" state="void" ref="#New"/></Old>
<Gone title="Gone"><status stage="impl" state="void"/></Gone>
</spec>"##;

const MARKDOWN: &str = r##"# D {#root}

## New {#New}
@relates:references spec://org.acme/auth/D#Old

## Old {#Old}
@status:spec/void ref="#New"

## Gone {#Gone}
@status:impl/void
"##;

const RUST: &str = r#"#[spec(implements = "spec://org.acme/auth/D#Old")]
fn legacy() {}
#[spec(implements = "spec://org.acme/auth/D#Gone")]
fn gone() {}
"#;

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#VIBE-CHECK-SURFACES-CODE-EDGES"
)]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED"
)]
fn check_reports_both_void_edges() -> anyhow::Result<()> {
    let user = UserScratch::new();
    let source = "crates/x/src/lib.rs";
    for (document, contents) in [("D.xml", XML), ("D.md", MARKDOWN)] {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let specs = vibe_core::layout::current_specs_root();
        fs::create_dir_all(root.join(&specs))?;
        fs::write(root.join(&specs).join(document), contents)?;
        fs::write(
            root.join("vibe.toml"),
            "[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '0.1.0'\n",
        )?;
        fs::write(
            root.join("specmap.toml"),
            format!(
                "namespace = 'org.acme/auth'\nscan_roots = ['crates/*']\nspec_roots = ['{}']\n",
                specs.to_string_lossy().replace('\\', "/")
            ),
        )?;
        fs::create_dir_all(root.join("crates/x/src"))?;
        fs::write(root.join(source), RUST)?;
        vibe_workspace::specmap_authority::publish(
            &vibe_workspace::Workspace::load(root)?,
            root,
            &std::collections::BTreeMap::from([(".".into(), Vec::new())]),
        )?;

        let output = user
            .vibe()
            .args(["check", "--json", "--path"])
            .arg(root)
            .output()?;
        let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "{document}: {error}; stderr: {}",
                String::from_utf8_lossy(&output.stderr)
            )
        });
        let findings = report["findings"].as_array().expect("check findings");
        let edges: Vec<_> = findings
            .iter()
            .filter(|row| {
                row["message"]
                    .as_str()
                    .is_some_and(|m| m.starts_with("code-edge-to-tombstone:"))
            })
            .collect();
        assert_eq!(edges.len(), 2, "{document}: {report}");
        for (line, symbol, target, fix) in [
            (
                1,
                "legacy",
                "Old",
                Some("update the code edge to spec://org.acme/auth/D#New"),
            ),
            (3, "gone", "Gone", None),
        ] {
            let mut expected = json!({
                "check": "unit_links", "severity": "warning", "path": source, "line": line,
                "message": format!("code-edge-to-tombstone: x::{symbol} targets spec://org.acme/auth/D#{target}")
            });
            if let Some(fix) = fix {
                expected["fix"] = json!(fix);
            }
            assert!(
                edges.contains(&&expected),
                "{document}: expected {expected} in {edges:?}"
            );
        }
        assert!(
            findings.iter().any(|row| row["check"] == "unit_links"
                && row["severity"] == "warning"
                && row["message"]
                    .as_str()
                    .is_some_and(|m| m.starts_with("link-void:")
                        && m.contains("`spec://org.acme/auth/D#Old`")
                        && m.ends_with("its heir is `spec://org.acme/auth/D#New`"))),
            "{document}: {report}"
        );
        assert!(!root.join("specmap.json").exists());
    }
    Ok(())
}
