specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CHECK");
mod overlay_support;

use overlay_support::{ADDR, ID, Overlay, REMEMBER_ME, SESSION};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_core::{
    manifest::Manifest,
    progress::transfer::{Destination, Purpose, TransferEntry, TransferRecord},
    remap::{InstalledRemap, InstalledRemaps, offer_from_manifest},
};

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Replay",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim_end().into()
}

fn stdout(out: Output, code: i32) -> String {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn operation(class: &str, unit: &str, fields: &str) -> String {
    format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='{class}'\ntarget='{ADDR}#{unit}'\n{fields}\n"
    )
}

fn seed_pending(settings: &Path) {
    let mut record = TransferRecord::http(
        Purpose::PackageSource,
        "https://example.invalid/archive",
        Destination::Cache,
    );
    record.id = "orphan".into();
    record.pid = u32::MAX;
    let active = settings.join("transfers/active");
    fs::create_dir_all(&active).unwrap();
    fs::write(
        active.join("orphan.json"),
        serde_json::to_vec(&TransferEntry::active(record)).unwrap(),
    )
    .unwrap();
    let manifest = Manifest::parse_str("[package]\ngroup='org.example'\nname='policy'\nversion='1.0.0'\nkind='remap'\n[[remap]]\nprefix='https://example.invalid/'\ndeny=true\nreason='fixture'\n").unwrap();
    let mut installed = InstalledRemaps::default();
    installed.upsert(InstalledRemap {
        package: offer_from_manifest(&manifest, "sha256:abc").unwrap(),
        registry: None,
        installed: "2026-12-03T00:00:00Z".into(),
    });
    installed.store(settings).unwrap();
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(|entry| {
            let entry = entry.unwrap();
            let bytes = entry
                .file_type()
                .is_file()
                .then(|| fs::read(entry.path()).unwrap());
            (entry.into_path(), bytes)
        })
        .collect()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CHECK")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MISSING-REF")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY")]
fn check_replay_preserves_pins_row_shape_and_usage() {
    let o = Overlay::new(
        "schema=1",
        &[("op-1.xml", &REMEMBER_ME.replace("REMEMBER-ME", "LOGOUT"))],
    );
    let root = o.root.path();
    let manifest = o.change_dir().join("change.toml");
    let mut doc: toml::Table = o.read(&manifest).parse().unwrap();
    doc.remove("origins");
    fs::write(&manifest, toml::to_string(&doc).unwrap()).unwrap();
    let delta = o.change_dir().join("delta.toml");
    let payload = "payload='payload/op-1.xml'";
    let pin = o.digest("LOGOUT");
    fs::write(
        &delta,
        operation("retext", "LOGOUT", &format!("{payload}\nbase='{pin}'")),
    )
    .unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "original"]);
    let first = git(root, &["rev-parse", "HEAD"]);
    fs::write(
        o.session_path(),
        SESSION.replace("on request", "after confirmation"),
    )
    .unwrap();
    git(root, &["commit", "-qam", "change logout"]);
    let main = git(root, &["rev-parse", "HEAD"]);
    fs::write(o.session_path(), SESSION).unwrap();

    let check = |args: &[&str]| o.user.vibe().current_dir(root).args(args).output().unwrap();
    let ordinary = stdout(check(&["--json", "change", "check", ID]), 0);
    let expected = format!(
        r#"{{
  "protocol": "vibe-change-check/1",
  "passed": true,
  "changes": [
    {{
      "id": "{ID}",
      "passed": true,
      "problems": [],
      "origin_freshness": "none",
      "freshness": "fresh",
      "operations": [
        {{
          "id": "op-1",
          "class": "retext",
          "target": "{ADDR}#LOGOUT",
          "freshness": "fresh",
          "already_applied": false
        }}
      ]
    }}
  ]
}}
"#
    );
    assert_eq!(ordinary, expected);

    seed_pending(&o.user.settings);
    let before_project = snapshot(root); // includes the Git index and original delta
    let before_settings = snapshot(&o.user.settings); // includes transfer and remap state
    let replay = |line: &str, code| {
        let args: Vec<_> = ["--json", "--accept-remap=org.example/policy"]
            .into_iter()
            .chain(line.split_whitespace())
            .collect();
        stdout(check(&args), code)
    };
    let divergent = replay(
        "change check --against main native:chg-0123456789abcdef0123456789abcdef",
        1,
    );
    let stale: Value = serde_json::from_str(&divergent).unwrap();
    assert_eq!(stale["passed"], false);
    assert_eq!(stale["changes"].as_array().unwrap().len(), 1);
    let row = &stale["changes"][0];
    assert_eq!(row["id"], ID);
    assert_eq!(row["passed"], false);
    assert_eq!(row["origin_freshness"], "none");
    assert_eq!(row["freshness"], "stale");
    assert_eq!(row["operations"][0]["freshness"], "stale");
    let labelled = |reference: &str, oid: &str| {
        format!(
            "\"id\": \"{ID}\",\n      \"target_ref\": \"{reference}\",\n      \"target_oid\": \"{oid}\","
        )
    };
    assert!(divergent.contains(&labelled("main", &main)));
    assert_eq!(
        replay(&format!("change check --against {first} {ID}"), 0),
        expected.replace(&format!("\"id\": \"{ID}\","), &labelled(&first, &first))
    );
    let text = stdout(
        check(&[
            "--accept-remap=org.example/policy",
            "change",
            "check",
            "--against",
            "main",
            ID,
        ]),
        1,
    );
    assert!(text.contains(&format!("target_ref=main target_oid={main}")));
    for line in [
        "change check --against main",
        "change check --against main a b",
    ] {
        assert_eq!(replay(&format!("{line} --path nonexistent"), 2), "");
    }
    let missing = check(&[
        "--json",
        "--accept-remap=org.example/policy",
        "change",
        "check",
        "--against",
        "no-such-ref",
        ID,
    ]);
    assert_eq!(missing.status.code(), Some(1), "{missing:?}");
    assert!(missing.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&missing.stderr)
            .matches("replay target no-such-ref not found in this repository")
            .count(),
        1
    );
    assert_eq!(snapshot(root), before_project);
    assert_eq!(snapshot(&o.user.settings), before_settings);

    fs::write(
        o.session_path(),
        SESSION.replace("LEGACY-GRACE", "ONLY-HERE"),
    )
    .unwrap();
    fs::write(
        o.change_dir().join("payload/op-1.xml"),
        REMEMBER_ME.replace("REMEMBER-ME", "ONLY-HERE"),
    )
    .unwrap();
    let run = |class: &str, unit: &str, fields: &str, code| {
        fs::write(&delta, operation(class, unit, fields)).unwrap();
        let report: Value =
            serde_json::from_str(&replay(&format!("change check --against main {ID}"), code))
                .unwrap();
        report["changes"][0].clone()
    };
    let absent = run("retext", "ONLY-HERE", payload, 1);
    assert_eq!(absent["origin_freshness"], "none");
    assert_eq!(absent["freshness"], "unknown");
    assert_eq!(
        absent["problems"],
        serde_json::json!([format!("operation op-1 target {ADDR}#ONLY-HERE is missing")])
    );
    let parent = run("move", "LOGOUT", &format!("parent='{ADDR}#ONLY-HERE'"), 1);
    assert_eq!(
        parent["problems"],
        serde_json::json!([format!("operation op-1 parent {ADDR}#ONLY-HERE is missing")])
    );
    let applied = run("rename", "ONLY-HERE", "to_key='LOGOUT'", 0);
    assert_eq!(applied["operations"][0]["already_applied"], true);
    assert_eq!(applied["problems"], serde_json::json!([]));
}
