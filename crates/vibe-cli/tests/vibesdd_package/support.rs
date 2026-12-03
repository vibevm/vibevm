specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP");

use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Output,
};
use tempfile::TempDir;
use vibe_core::{Group, manifest::Manifest};
use vibe_test_support::UserScratch;
use vibe_workspace::vibedeps::slot_abs_path;

const PACKAGE: &str = "org.vibevm.world/vibesdd";
const SOURCE: &str = "bootstrap/principles.xml";
const TARGET: &str = "vibevm/vibespecs/principles.xml";
const PROCESS: &str = "vibevm/vibespecs/processes/vibesdd.toml";
const SNIPPET: &str = "vibevm/vibespecs/boot/00-flow-vibesdd.xml";
const STARTER: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">Principles</title>\n</spec>\n";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const DOC: &str = "spec://org.fixture/demo/principles";
const FIRST: &str = "spec://org.fixture/demo/principles#FIRST";

pub(super) fn registry() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap()
}

pub(super) fn init_package(reg: &Path) -> (TempDir, UserScratch, PathBuf, Output) {
    let tmp = tempfile::tempdir().unwrap();
    let user = UserScratch::new();
    let root = tmp.path().join("demo");
    let out = user
        .vibe()
        .current_dir(tmp.path())
        .args([
            "--offline",
            "init",
            "demo",
            "--group",
            "org.fixture",
            "--from-flow",
            "org.vibevm.world/vibesdd@=1.0.14",
            "--registry",
        ])
        .arg(reg)
        .output()
        .unwrap();
    (tmp, user, root, out)
}

fn assert_success(out: &Output, args: &[&str]) {
    assert!(out.status.success(), "{args:?}: {out:?}");
}

fn run(user: &UserScratch, root: &Path, args: &[&str]) -> Output {
    let out = user.vibe().current_dir(root).args(args).output().unwrap();
    assert_success(&out, args);
    out
}

fn report(user: &UserScratch, root: &Path, args: &[&str]) -> Value {
    let out = run(user, root, &[&["--json"][..], args].concat());
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}; {out:?}"))
}

fn toml_doc(path: &Path) -> Value {
    let doc: toml::Value = toml::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    serde_json::to_value(doc).unwrap()
}

fn check_package(dir: &Path) {
    let path = dir.join("vibe.toml");
    Manifest::read(&path).unwrap();
    let m = toml_doc(&path);
    assert_eq!(
        m["package"],
        json!({
            "name":"vibesdd", "group":"org.vibevm.world", "version":"1.0.14", "kind":"flow",
            "epoch":1, "format":"normal", "authors":["Oleg Chirukhin"], "license":"UPL-1.0",
            "description":"Spec-driven changes, review and adoption", "keywords":["sdd","change"]
        })
    );
    assert_eq!(
        m["compatibility"],
        json!({"min_vibe_version":"1.0.14", "requires_kinds":[]})
    );
    assert_eq!(
        m["requires"]["packages"],
        json!({"flow:org.vibevm.world/git-practices":"=1.0.13"})
    );
    assert_eq!(
        m["recommends"]["packages"],
        json!(["org.vibevm.world/multi-user-planning@1.0.13"])
    );
    assert_eq!(
        m["bootstrap"],
        json!({"default_process":"vibesdd","files":[{"source":SOURCE,"target":TARGET}]})
    );
    assert_eq!(m["process"], json!([{"name":"vibesdd","path":PROCESS}]));
    assert_eq!(
        m["boot_snippet"],
        json!({"source":SNIPPET,"category":"flow","concepts":["spec-driven development"]})
    );
    let snippet = fs::read(dir.join(SNIPPET)).unwrap();
    assert!(snippet.is_ascii() && (1..=500).contains(&snippet.len()));
    assert_eq!(fs::read(dir.join(SOURCE)).unwrap(), STARTER);
    assert_eq!(
        toml_doc(&dir.join(PROCESS)),
        json!({
            "schema":1, "name":"vibesdd", "artifact":[
                {"id":"intent","role":"intent"}, {"id":"acceptance","role":"acceptance"},
                {"id":"delta","patterns":["delta.toml"],"needs":["intent","acceptance"]},
                {"id":"work","role":"work","needs":["intent","acceptance"]}
            ], "gate":[
                {"id":"no-open-questions","kind":"no-open-questions"},
                {"id":"non-empty-artifact","kind":"non-empty-artifact","artifact":"acceptance"},
                {"id":"pins-fresh","kind":"pins-fresh"}
            ]
        })
    );
}

fn check_projection(user: &UserScratch, root: &Path) {
    let list = report(user, root, &["skill", "list"]);
    let skills = list["skills"].as_array().unwrap();
    let mut names: Vec<_> = skills
        .iter()
        .filter(|s| s["package"] == PACKAGE)
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    if names.is_empty() {
        // This smoke uses the complete registry, including the recommended package.
        assert!(
            skills
                .iter()
                .any(|s| s["package"] == "org.vibevm.world/multi-user-planning"
                    && s["name"] == "steward-status")
        );
        names.push("steward-status");
    }
    for name in names {
        let dry = report(
            user,
            root,
            &[
                "skill",
                "install",
                "--agent",
                "claude",
                "--scope",
                "project",
                "--dry-run",
                "--skill",
                name,
            ],
        );
        assert!(
            dry["results"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["skill"] == name)
        );
        assert_eq!(dry["unresolved_references"], json!([]));
    }
}

pub(super) fn exercise_package() -> (TempDir, UserScratch, PathBuf) {
    let reg = registry();
    let (tmp, user, root, init) = init_package(&reg);
    assert_success(&init, &["init", "--from-flow"]);
    check_package(&reg.join("org.vibevm.world/vibesdd/v1.0.14"));
    check_package(&slot_abs_path(
        &root,
        &Group::parse("org.vibevm.world").unwrap(),
        "vibesdd",
        &"1.0.14".parse().unwrap(),
    ));
    assert_eq!(
        toml_doc(&root.join("vibe.toml"))["project"]["process"],
        "vibesdd"
    );
    let starter = root.join(TARGET);
    assert_eq!(fs::read(&starter).unwrap(), STARTER);
    run(&user, &root, &["check"]);
    let fmt = report(&user, &root, &["spec", "fmt", "--check", "principles.xml"]);
    assert_eq!(fmt["state"], "ok");
    let files = fmt["files"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["canonical"], true);
    assert_eq!(files[0]["written"], false);
    assert_eq!(files[0]["comments"], json!([]));

    run(
        &user,
        &root,
        &["change", "new", "--title", "First principle", "--id", ID],
    );
    let change = root.join("vibevm/vibespecs/changes").join(ID);
    fs::write(change.join("intent.md"), "# Intent\nReturn one receipt.\n").unwrap();
    fs::write(
        change.join("acceptance.md"),
        "# Acceptance\nOne receipt is returned.\n",
    )
    .unwrap();
    let op = report(
        &user,
        &root,
        &[
            "change",
            "op",
            "add",
            "--change",
            ID,
            "--target",
            FIRST,
            "--parent",
            DOC,
            "--title",
            "First",
            "--kind",
            "req",
            "--key",
            "First",
            "--body",
            "Return one receipt.",
            "--pin",
        ],
    );
    assert_eq!(op["operation"]["base"], "absent");
    let plan = report(&user, &root, &["change", "apply", ID, "--plan-only"]);
    assert_eq!(plan["freshness"], "fresh");
    assert_eq!(plan["operations"][0]["outcome"], "apply");
    assert_eq!(fs::read(&starter).unwrap(), STARTER);
    let apply = report(&user, &root, &["change", "apply", ID]);
    assert_eq!(apply["outcome"], "applied");
    assert_eq!(apply["files"], json!([TARGET]));
    for (command, key) in [("units", "units"), ("requirements", "rows")] {
        let found = report(&user, &root, &[command, "--address-prefix", FIRST]);
        assert!(
            found[key]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["address"] == FIRST),
            "{found}"
        );
    }
    run(&user, &root, &["check"]);
    check_projection(&user, &root);
    (tmp, user, root)
}
