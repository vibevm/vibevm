specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND");

use serde_json::{Value, json};
mod common;
use common::leftovers::Watched;
use std::{fs, path::Path, process::Output};
use vibe_specdoc::{from_markdown, from_xml, to_markdown, to_xml};
use vibe_test_support::UserScratch;

fn project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='local.demo'\nname='demo'\nversion='1.0.0'\n",
    )
    .unwrap();
    tmp
}

fn spec_new(user: &UserScratch, root: &Path, path: &str, args: &[&str]) -> Output {
    user.vibe()
        .current_dir(root)
        .args(["spec", "new", path, "--title", "Payments"])
        .args(args)
        .output()
        .unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND")]
fn foundation_new_xml() {
    let user = UserScratch::new();
    let tmp = project();
    let root = tmp.path();
    let watched = Watched::default().root("project", root);
    let run = |path, args: &[&str]| spec_new(&user, root, path, args);
    let path = "domain/payments.xml";
    let full = ["--id", "PAY", "--kind", "req", "--json"];
    let output = run(path, &full);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    let expected = json!({"protocol":"vibe-spec-new/1","state":"created","path":path,"address":"spec://local.demo/demo/domain/payments","diagnostics":[]});
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report, expected);
    let xml = r#"<spec xmlns="https://vibevm.org/spec/1"><title id="root">Payments</title><section id="PAY" title="Payments" kind="req"></section></spec>"#;
    let specs = root.join("vibevm/vibespecs");
    assert_eq!(
        fs::read(specs.join(path)).unwrap(),
        to_xml(&from_xml(xml).unwrap()).as_bytes()
    );
    let bytes = watched.snapshot();
    for path in [path, "domain/payments.md"] {
        let out = run(path, &full);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stderr.is_empty());
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["diagnostics"][0]["code"], "target-exists");
        assert_eq!(report["path"], path);
        assert_eq!(watched.snapshot(), bytes);
    }
    let bare = "bare.xml";
    let out = run(bare, &[]);
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    assert_eq!(out.stdout, b"spec://local.demo/demo/bare\n");
    let title = from_xml(&fs::read_to_string(specs.join(bare)).unwrap()).unwrap();
    assert_eq!(title.sections.len(), 0);
    assert_eq!(title.title.unwrap().text, "Payments");
    let bytes = watched.snapshot();
    for (p, opts) in [
        ("bad.xml", &["--format", "md"][..]),
        ("../bad.xml", &[]),
        ("bad.xml", &["--id", "root"]),
        ("bad.xml", &["--id", "9x"]),
        ("bad.xml", &["--id", "X", "--kind", "scenario"]),
        ("bad.xml", &["--kind", "req"]),
        ("bad.xml", &["--id", "X", "--kind", "other"]),
        ("bad.md", &["--format", "xml"]),
    ] {
        let text = run(p, opts);
        assert_eq!(text.status.code(), Some(1));
        assert!(text.stdout.is_empty());
        let mut flags = opts.to_vec();
        flags.push("--json");
        let out = run(p, &flags);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stderr.is_empty());
        let d: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(d["state"], "refused");
        assert_eq!(d["address"], Value::Null);
        let valid_path = (!p.starts_with("..")).then_some(p);
        assert_eq!(d["path"], json!(valid_path));
        let diag = &d["diagnostics"][0];
        assert_eq!(diag["code"], "unsupported-construct");
        let msg = diag["message"].as_str().unwrap();
        assert!(msg.starts_with(&format!("cannot create {p}: ")));
        assert_eq!(
            text.stderr,
            format!("{msg}\nuse an unoccupied editable native spec path\n").as_bytes()
        );
        assert_eq!(watched.snapshot(), bytes);
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-CONTENT")]
fn foundation_new_markdown() {
    let user = UserScratch::new();
    let md = "common/PROP-021-pay.md";
    let xml = "common/PROP-021-pay.xml";
    for design in [false, true] {
        let mut flags = vec!["--json"];
        let section = if design {
            flags.extend(["--id", "PAY", "--kind", "design"]);
            r#"<section id="PAY" title="Payments" kind="design"></section>"#
        } else {
            ""
        };
        let expected = from_xml(&format!(r#"<spec xmlns="https://vibevm.org/spec/1"><title id="root">Payments</title>{section}</spec>"#)).unwrap();
        for (path, twin) in [(md, xml), (xml, md)] {
            let tmp = project();
            let root = tmp.path();
            let specs = root.join("vibevm/vibespecs");
            let mut opts = flags.clone();
            if path == md && design {
                opts.extend(["--format", "md"]);
            }
            let created = spec_new(&user, root, path, &opts);
            assert!(created.status.success(), "{created:?}");
            assert!(created.stderr.is_empty());
            let report: Value = serde_json::from_slice(&created.stdout).unwrap();
            assert_eq!(
                report,
                json!({"protocol":"vibe-spec-new/1", "state":"created", "path":path, "address":"spec://local.demo/demo/common/PROP-021", "diagnostics":[]})
            );
            let bytes = fs::read_to_string(specs.join(path)).unwrap();
            if path == md {
                assert_eq!(from_markdown(&bytes).unwrap(), expected);
                assert_eq!(bytes, to_markdown(&expected));
            } else {
                assert_eq!(from_xml(&bytes).unwrap(), expected);
                assert_eq!(bytes, to_xml(&expected));
            }
            let refused = spec_new(&user, root, twin, &flags);
            assert_eq!(refused.status.code(), Some(1));
            assert!(refused.stderr.is_empty());
            let report: Value = serde_json::from_slice(&refused.stdout).unwrap();
            assert_eq!(report["state"], "refused");
            assert_eq!(report["diagnostics"][0]["code"], "target-exists");
            assert_eq!(fs::read_to_string(specs.join(path)).unwrap(), bytes);
            assert!(!specs.join(twin).try_exists().unwrap());
        }
    }
}
