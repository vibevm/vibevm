//! End-to-end coverage of `vibe process status` (PROP-084 ##STATUS-COMMAND).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND");

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use vibe_test_support::UserScratch;

const CHANGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
const ID: &str = "chg-0123456789abcdef0123456789abcdef";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn change_dir() -> String {
    vibe_core::machine_json_path(
        &vibe_core::layout::current_specs_root()
            .join("changes")
            .join(ID),
    )
}

fn project() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "vibe.toml",
        "[project]\ngroup = \"org.fixture\"\nname = \"alpha\"\nversion = \"1.0.0\"\n",
    );
    write(
        root.path(),
        &format!("{}/change.toml", change_dir()),
        CHANGE,
    );
    write(
        root.path(),
        &format!("{}/intent.md", change_dir()),
        "# Intent\n",
    );
    root
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}

fn status(user: &UserScratch, root: &Path, args: &[&str]) -> std::process::Output {
    user.vibe()
        .args(args)
        .arg("--path")
        .arg(root)
        .output()
        .unwrap()
}

#[test]
fn json_prints_exactly_the_status_document() {
    let user = UserScratch::new();
    let root = project();
    let out = status(
        &user,
        root.path(),
        &["--json", "process", "status", "--change", ID],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::str::from_utf8(&out.stdout).unwrap();
    let document: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(
        document,
        serde_json::json!({"protocol":"vibe-process-status/1", "change":ID, "directory":change_dir(), "dialect":"native", "edition":null, "mount":null, "process":"native", "artifacts":[
            {"id":"intent","state":"done","skipped":false,"files":["intent.md"],"missing":[]},
            {"id":"acceptance","state":"ready","skipped":false,"files":[],"missing":[]},
            {"id":"delta","state":"waiting","skipped":false,"files":[],"missing":["acceptance"]},
            {"id":"work","state":"waiting","skipped":false,"files":[],"missing":["acceptance"]}
        ]})
    );
    let offsets = [
        "protocol",
        "change",
        "directory",
        "dialect",
        "edition",
        "mount",
        "process",
        "artifacts",
    ]
    .map(|key| text.find(&format!("\"{key}\"")).unwrap());
    assert!(offsets.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn text_and_quiet_forms() {
    let user = UserScratch::new();
    let root = project();
    let header = format!("process-status: change={ID} process=native dialect=native artifacts=4\n");
    let text = status(&user, root.path(), &["process", "status", "--change", ID]);
    assert!(text.status.success());
    assert_eq!(
        String::from_utf8(text.stdout).unwrap(),
        format!(
            "{header}intent state=done files=1\nacceptance state=ready files=0\ndelta state=waiting files=0 needs=acceptance\nwork state=waiting files=0 needs=acceptance\n"
        )
    );
    let quiet = status(
        &user,
        root.path(),
        &["--quiet", "process", "status", "--change", ID],
    );
    assert!(quiet.status.success());
    assert_eq!(String::from_utf8(quiet.stdout).unwrap(), header);
}

#[test]
fn refusals_exit_one_and_print_no_report() {
    let user = UserScratch::new();
    let root = project();
    let args = ["process", "status", "--change", "nope"];
    let human = status(&user, root.path(), &args);
    assert_eq!(human.status.code(), Some(1));
    assert!(human.stdout.is_empty());
    assert!(String::from_utf8_lossy(&human.stderr).contains("no change `nope` in this project"));
    let json = status(
        &user,
        root.path(),
        &["--json", "process", "status", "--change", "nope"],
    );
    assert_eq!(json.status.code(), Some(1));
    assert!(json.stdout.is_empty());
    assert!(
        serde_json::from_slice::<serde_json::Value>(&json.stderr)
            .unwrap()
            .get("error")
            .is_some()
    );
    assert_eq!(
        status(&user, root.path(), &["process", "status"])
            .status
            .code(),
        Some(2)
    );
}

const NATIVE_REPORT_V1: &str = r#"{
  "protocol": "vibe-process-status/1",
  "change": "chg-0123456789abcdef0123456789abcdef",
  "directory": "@DIRECTORY@",
  "dialect": "native",
  "edition": null,
  "mount": null,
  "process": "native",
  "artifacts": [
    {
      "id": "intent",
      "state": "done",
      "skipped": false,
      "files": [
        "intent.md"
      ],
      "missing": []
    },
    {
      "id": "acceptance",
      "state": "ready",
      "skipped": false,
      "files": [],
      "missing": []
    },
    {
      "id": "delta",
      "state": "waiting",
      "skipped": false,
      "files": [],
      "missing": [
        "acceptance"
      ]
    },
    {
      "id": "work",
      "state": "waiting",
      "skipped": false,
      "files": [],
      "missing": [
        "acceptance"
      ]
    }
  ]
}
"#;

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-STATUS-PROTOCOL")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-STATUS-TEXT")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#BUILT-IN-DEFAULT-UNCHANGED")]
fn cli_gate_flag_controls_protocol_and_text() {
    let user = UserScratch::new();
    let tmp = project();
    let root = tmp.path();
    let stdout = |args: &[&str]| {
        let out = status(&user, root, args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    };
    let json = ["--json", "process", "status", "--change", ID];
    let text = ["process", "status", "--change", ID];
    let with_gates = ["--with-gates"];
    let before = snapshot(root);
    let v1 = NATIVE_REPORT_V1.replace("@DIRECTORY@", &change_dir());
    assert_eq!(stdout(&json), v1.as_bytes());
    let v2 = v1
        .replace("vibe-process-status/1", "vibe-process-status/2")
        .replace("\n  ]\n}\n", "\n  ],\n  \"gates\": []\n}\n");
    assert_eq!(stdout(&[&json[..], &with_gates].concat()), v2.as_bytes());
    assert_eq!(stdout(&[&text[..], &with_gates].concat()), stdout(&text));
    assert_eq!(snapshot(root), before);

    let desk = "schema=1\nname='desk'\n[[artifact]]\nid='intent'\nrole='intent'\n\
                [[gate]]\nid='proof'\nkind='review-recorded'\npattern='review.md'\n";
    let desk_path = "vibevm/vibespecs/processes/desk.toml";
    write(root, desk_path, desk);
    write(
        root,
        &format!("{}/change.toml", change_dir()),
        &CHANGE.replace("[metadata]", "[metadata]\nprocess='desk'"),
    );
    let before = snapshot(root);
    let report: serde_json::Value = serde_json::from_slice(&stdout(&json)).unwrap();
    assert_eq!(report["protocol"], "vibe-process-status/2");
    assert_eq!(report["process"], "desk");
    assert_eq!(report["gates"][0]["id"], "proof");
    assert_eq!(report["gates"][0]["status"], "unsatisfied");
    let header = format!("process-status: change={ID} process=desk dialect=native artifacts=1\n");
    assert_eq!(
        stdout(&text),
        format!("{header}intent state=done files=1\nproof unsatisfied\n").as_bytes()
    );
    assert_eq!(
        stdout(&[&["--quiet"][..], &text].concat()),
        header.as_bytes()
    );
    assert_eq!(snapshot(root), before);

    write(root, desk_path, &desk.replace("pattern='review.md'", ""));
    let before = snapshot(root);
    let refused = status(&user, root, &json);
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    let diagnostic: serde_json::Value = serde_json::from_slice(&refused.stderr).unwrap();
    assert_eq!(
        diagnostic["error"]
            .as_str()
            .unwrap()
            .matches("bad-gate")
            .count(),
        1
    );
    assert_eq!(snapshot(root), before);
}

#[test]
fn the_command_writes_nothing() {
    let user = UserScratch::new();
    let root = project();
    let before = snapshot(root.path());
    for (args, code) in [
        (&["--json", "process", "status", "--change", ID][..], 0),
        (&["process", "status", "--change", ID][..], 0),
        (&["process", "status", "--change", "nope"][..], 1),
    ] {
        assert_eq!(status(&user, root.path(), args).status.code(), Some(code));
        assert_eq!(snapshot(root.path()), before);
        assert!(!root.path().join(".vibe").exists());
    }
}
