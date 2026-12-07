specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID");
mod common;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs};
use vibe_requirements::change::read_change_model;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REMOVE")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-RENAME")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-MOVE")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPORT")]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID"
)]
fn foundation_op_structural() {
    const ID: &str = "local-demo";
    const A: &str = "spec://local.demo/demo/rules#A";
    const B: &str = "spec://local.demo/demo/rules#B";
    const C: &str = "spec://local.demo/demo/rules#C";
    const D: &str = "spec://local.demo/demo/rules#D";
    const P: &str = "spec://local.demo/demo/rules";
    let user = common::UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let manifest = "[project]\ngroup='local.demo'\nname='demo'\nversion='1.0.0'\n";
    fs::write(root.join("vibe.toml"), manifest).unwrap();
    let watched = common::leftovers::Watched::default().root("project", root);
    let run = |args: &[&str]| {
        let mut cmd = user.vibe();
        cmd.current_dir(root)
            .arg("change")
            .args(args)
            .output()
            .unwrap()
    };
    let new = run(&["new", "--title", "Demo", "--id", ID]);
    assert!(new.status.success(), "{new:?}");
    let selected = vibe_workspace::Workspace::discover_selected(root).unwrap();
    let model = || read_change_model(&selected, ID).unwrap();
    let dir = root.join(model().directory);
    fs::write(
        root.join(vibe_core::layout::current_specs_root())
            .join("rules.xml"),
        r#"<spec xmlns="https://vibevm.org/spec/1"><title>Rules</title></spec>"#,
    )
    .unwrap();
    let delta = dir.join("delta.toml");
    assert!(!delta.exists());
    let invoke = |args: &[&str]| {
        let flags = [&["op"][..], args, &["--change", ID, "--json"]].concat();
        run(&flags)
    };
    let report = |args: &[&str], code| {
        let out = invoke(args);
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let success = |args: &[&str], expected: Value| {
        let envelope = json!({"protocol":"vibe-change-op/1","change":ID,"operation":expected,"diagnostics":[]});
        assert_eq!(report(args, 0), envelope);
        let saved = model();
        let op = saved.operations.last().unwrap();
        let fields = op.wire_fields().collect::<BTreeMap<_, _>>();
        assert_eq!(json!(fields), expected);
    };
    success(
        &["remove", "--target", A, "--reason", "obsolete", "--heir", B],
        json!({"id":"op-001","class":"remove","target":A,"reason":"obsolete","heir":B}),
    );
    success(
        &["rename", "--target", C, "--to-key", "NEW"],
        json!({"id":"op-002","class":"rename","target":C,"to_key":"NEW"}),
    );
    success(
        &["move", "--target", D, "--parent", P],
        json!({"id":"op-003","class":"move","target":D,"parent":P}),
    );
    let refuse = |args: &[&str], code: &str, reason: &str| {
        let unchanged = watched.snapshot();
        let r = report(args, 1);
        assert_eq!(r["operation"], json!({}));
        let ds = r["diagnostics"].as_array().unwrap();
        assert_eq!(ds.len(), 1);
        assert_eq!(ds[0]["code"], code);
        assert_eq!(ds[0]["severity"], "error");
        assert!(ds[0]["message"].as_str().unwrap().contains(reason));
        assert!(!ds[0]["fix"].as_str().unwrap().is_empty());
        assert_eq!(watched.snapshot(), unchanged);
    };
    let invalid = "unsupported-construct";
    let bad_id = ["remove", "--target", A, "--op-id", "bad"];
    let taken = ["remove", "--target", A, "--op-id", "op-001"];
    let foreign = "spec://local.demo/other/rules#A";
    let other_doc = "spec://local.demo/demo/other";
    refuse(&bad_id, invalid, "operation-id");
    refuse(&taken, "target-exists", "duplicate-id");
    refuse(&["remove", "--target", foreign], invalid, "target");
    refuse(
        &["move", "--target", A, "--parent", other_doc],
        invalid,
        "parent",
    );
    refuse(&["remove", "--target", A, "--heir", P], invalid, "heir");
    let remove = ["remove", "--target", A];
    let lock = dir.join("delta.lock");
    fs::write(&lock, b"held").unwrap();
    refuse(&remove, "concurrent-manifest-edit", "delta.lock");
    fs::remove_file(lock).unwrap();
    let before = watched.snapshot();
    let rename = ["rename", "--target", A, "--to-key", "NEW"];
    let unknown = invoke(&[&rename[..], &["--to-title", "Oops"]].concat());
    assert!(!unknown.status.success());
    assert_eq!(watched.snapshot(), before);
    let row = format!("{{id='op-001', class='remove', target='{A}', reason='x#],'}}");
    let block = format!("[[operation]]\nid='op-001'\nclass='remove'\ntarget='{A}'");
    for (prefix, suffix) in [
        ("schema=1 # e\noperation = [".into(), "]"),
        (format!("schema=1\noperation=[{row}"), "] # tail"),
        (format!("schema=1\noperation=[\n{row}, # ]\n"), "] # tail\n"),
        (format!("schema=1\noperation=[{row} # ,\n"), "]"),
        (format!("schema=1\n{block} # tail"), ""),
        (format!("schema=1\n{block}\n"), ""),
    ] {
        let source = format!("{prefix}{suffix}");
        fs::write(&delta, &source).unwrap();
        let old = model().operations;
        let r = report(&["remove", "--target", A, "--reason", "say \"hi\" #,]"], 0);
        let after = fs::read_to_string(&delta).unwrap();
        assert!(after.starts_with(&prefix) && after.ends_with(suffix));
        assert_eq!(after.ends_with('\n'), source.ends_with('\n'));
        let ops = model().operations;
        assert_eq!(ops.len(), old.len() + 1);
        assert_eq!(ops[..old.len()], old);
        assert_eq!(ops[old.len()].id, r["operation"]["id"]);
    }
    for (ids, expected) in [(vec![1, 3], "op-002"), ((1..=999).collect(), "op-1000")] {
        let mut source = "schema=1\n".to_owned();
        for id in ids {
            source += &block.replace("op-001", &format!("op-{id:03}"));
            source.push('\n');
        }
        fs::write(&delta, source).unwrap();
        let r = report(&["remove", "--target", A], 0);
        assert_eq!(r["operation"]["id"], expected);
        assert_eq!(model().operations.last().unwrap().id, expected);
    }
    assert!(!dir.join("payload").exists());
}
