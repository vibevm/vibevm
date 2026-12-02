specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CHECK");

mod common;
use common::leftovers::Watched;
use serde_json::{Value, json};
use std::fs;
use vibe_test_support::UserScratch;

const MANIFEST: &str = "[project]\ngroup='local.demo'\nname='demo'\nversion='1.0.0'\n";
const B: &str = "<spec xmlns=\"https://vibevm.org/spec/1\">\n<!--one--><!--one--><title id=\"root\">B</title>\n</spec>\n";

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CHECK")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS")]
fn foundation_fmt_check_xml() {
    let user = UserScratch::new();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let manifest = root.join("vibe.toml");
    fs::write(&manifest, MANIFEST).unwrap();
    let run = |args: &[&str]| user.vibe().current_dir(root).args(args).output().unwrap();
    assert!(
        run(&["spec", "new", "a.xml", "--title", "A"])
            .status
            .success()
    );
    let specs = root.join("vibevm/vibespecs");
    fs::write(specs.join("b.xml"), B).unwrap();
    let watched = Watched::default().root("project", root);
    let check = |paths: &[&str], code: i32| {
        let before = watched.snapshot();
        let out = run(&[&["--json", "spec", "fmt", "--check"][..], paths].concat());
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        assert_eq!(before, watched.snapshot());
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let report = check(&["b.xml", "a.xml"], 1);
    let loc = json!({"file":"b.xml","line":2});
    let a = json!({"path":"a.xml","canonical":true,"written":false,"comments":[]});
    assert_eq!(
        report,
        json!({"protocol":"vibe-spec-fmt/1","mode":"check","state":"different","files":[a,{"path":"b.xml","canonical":false,"written":false,"comments":[loc,loc]}],"diagnostics":[]})
    );
    assert_eq!(check(&["a.xml", "b.xml"], 1), report);
    assert_eq!(
        check(&["a.xml"], 0),
        json!({"protocol":"vibe-spec-fmt/1","mode":"check","state":"ok","files":[a],"diagnostics":[]})
    );
    let before = watched.snapshot();
    let text = run(&["spec", "fmt", "--check", "b.xml", "a.xml"]);
    assert_eq!(text.status.code(), Some(1));
    assert_eq!(text.stdout, b"b.xml\n  b.xml:2\n  b.xml:2\n");
    assert!(text.stderr.is_empty());
    let write = run(&["--json", "spec", "fmt", "b.xml"]);
    assert_eq!(write.status.code(), Some(1));
    let json: Value = serde_json::from_slice(&write.stdout).unwrap();
    assert!(write.stderr.is_empty());
    assert_eq!(json["mode"], "write");
    assert_eq!(json["state"], "refused");
    assert_eq!(json["files"][0]["written"], false);
    assert_eq!(watched.snapshot(), before);

    let refused = |paths: &[&str], expected: &[&str]| {
        let report = check(paths, 1);
        assert_eq!(report["state"], "refused");
        let rows = report["files"].as_array().unwrap();
        assert_eq!(
            rows.iter()
                .map(|f| f["path"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
        assert!(rows.iter().all(|f| f["written"] == false));
        let diagnostics = report["diagnostics"].as_array().unwrap();
        assert!(!diagnostics.is_empty());
        for d in diagnostics {
            assert_eq!(d["code"], "unsupported-construct");
            assert!(d["message"].as_str().unwrap().starts_with("cannot format "));
            assert_eq!(d["fix"], "supply a regular editable native spec file");
        }
        report
    };
    for bad in ["../bad.xml", "missing.xml", "b.xml/child.xml"] {
        refused(&[bad, "b.xml"], &["b.xml"]);
    }
    let d = refused(&["missing.xml"], &[]);
    let text = run(&["spec", "fmt", "--check", "missing.xml"]);
    assert_eq!(text.status.code(), Some(1));
    assert!(text.stdout.is_empty());
    assert_eq!(
        String::from_utf8(text.stderr).unwrap(),
        format!(
            "{}\nsupply a regular editable native spec file\n",
            d["diagnostics"][0]["message"].as_str().unwrap()
        )
    );
    assert!(refused(&["b.xml", "b.xml"], &["b.xml"])["files"][0]["canonical"].is_null());
    fs::write(specs.join("B.xml"), B).unwrap();
    refused(&["b.xml", "B.xml"], &["B.xml"]);
    fs::hard_link(specs.join("b.xml"), specs.join("linked.xml")).unwrap();
    refused(&["linked.xml", "b.xml"], &["b.xml", "linked.xml"]);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("b.xml", specs.join("sym.xml")).unwrap();
        refused(&["sym.xml"], &[]);
    }
    fs::create_dir(specs.join("boot")).unwrap();
    fs::write(specs.join("boot/STATIC.xml"), B).unwrap();
    refused(&["boot/STATIC.xml"], &[]);
    fs::write(specs.join("parse.xml"), "<spec>").unwrap();
    let parse = refused(&["parse.xml", "a.xml"], &["a.xml", "parse.xml"]);
    assert_eq!(parse["files"][0], a);
    assert!(parse["files"][1]["canonical"].is_null());
    fs::write(&manifest, format!("{MANIFEST}sources=[]\n")).unwrap();
    refused(&["b.xml"], &[]);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS")]
fn foundation_fmt_batch_publish() {
    let user = UserScratch::new();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let specs = root.join("vibevm/vibespecs");
    fs::create_dir_all(&specs).unwrap();
    fs::write(root.join("vibe.toml"), MANIFEST).unwrap();
    let run = |args: &[&str]| user.vibe().current_dir(root).args(args).output().unwrap();
    assert!(
        run(&["spec", "new", "noop.xml", "--title", "Stable"])
            .status
            .success()
    );
    let noop = specs.join("noop.xml");
    let before = fs::metadata(&noop).unwrap();
    let xml = B.replace("<!--one--><!--one-->", "");
    let names: Vec<_> = (0..33).map(|i| format!("doc{i:02}.xml")).collect();
    for name in &names {
        fs::write(specs.join(name), &xml).unwrap();
    }
    let mut args = vec!["spec", "fmt", "noop.xml"];
    args.extend(names.iter().rev().map(String::as_str));
    let out = run(&args);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        names.join("\n") + "\n"
    );
    let after = fs::metadata(&noop).unwrap();
    assert_eq!(before.modified().unwrap(), after.modified().unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(before.ino(), after.ino());
    }

    let md = "# Payments {#root}\n\n## Pay {#PAY kind=req}\n";
    fs::write(
        specs.join("b.md"),
        format!("{md}\n\n`<!--literal-->`\n\n\n"),
    )
    .unwrap();
    fs::write(specs.join("a.xml"), B).unwrap();
    fs::write(specs.join("z.xml"), "<spec>").unwrap();
    let watched = Watched::default().root("project", root);
    let snapshot = watched.snapshot();
    for (flag, last) in [("--allow-comment-loss", "z.xml"), ("noop.xml", "b.md")] {
        let out = run(&["--json", "spec", "fmt", flag, "a.xml", last]);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stderr.is_empty());
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["state"], "refused");
        assert!(
            report["files"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["written"] == false)
        );
        if last == "b.md" {
            let d = &report["diagnostics"][0];
            assert_eq!(d["code"], "format-would-drop-comments");
            assert_eq!(d["message"], "formatting a.xml would drop XML comments");
            assert_eq!(
                d["fix"],
                "run vibe spec fmt with --allow-comment-loss to drop the listed comments"
            );
        }
        assert_eq!(watched.snapshot(), snapshot);
    }
    let out = run(&[
        "--json",
        "spec",
        "fmt",
        "--allow-comment-loss",
        "a.xml",
        "b.md",
    ]);
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let loc = json!({"file":"a.xml","line":2});
    assert_eq!(report["files"][0]["comments"], json!([loc, loc]));
    assert_eq!(report["files"][1]["comments"], json!([]));
    assert!(
        report["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["written"] == true)
    );
    assert!(fs::read_to_string(specs.join("b.md")).unwrap().contains(md));
    let out = run(&["spec", "fmt", "--check", "a.xml", "b.md"]);
    assert!(out.status.success() && out.stdout.is_empty(), "{out:?}");
}
