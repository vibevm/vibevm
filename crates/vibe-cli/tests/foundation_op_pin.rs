specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-COMMAND");

use serde_json::{Value, json};
use std::{fs, process::Output};
use vibe_test_support::UserScratch;

const ID: &str = "local-demo";
const DOC: &str = "spec://local.demo/demo/common/PROP-021";
const LIVE: &str = "spec://local.demo/demo/common/PROP-021#PAY";
const FREE: &str = "spec://local.demo/demo/common/PROP-021#NEW";

fn report(out: Output, status: i32) -> Value {
    assert_eq!(out.status.code(), Some(status), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-COMMAND")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#FOUNDATION-CODES")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PIN")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPORT")]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-DEFAULT-IS-NOT-FRESH"
)]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
fn foundation_op_append_and_pin() {
    for ext in ["xml", "md"] {
        let user = UserScratch::new();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let run = |args: &[&str]| user.vibe().current_dir(root).args(args).output().unwrap();
        let rel = format!("common/PROP-021-pay.{ext}");
        let file = format!("vibevm/vibespecs/{rel}");
        let mut manifest =
            "[project]\ngroup='local.demo'\nname='demo'\nversion='1.0.0'\n".to_owned();
        if ext == "md" {
            manifest += &format!(
                "[[project.sources]]\nfile='{file}'\nmedia='text/markdown'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n"
            );
        }
        fs::write(root.join("vibe.toml"), manifest).unwrap();
        assert!(
            run(&["spec", "new", &rel, "--title", "Payments", "--id", "PAY"])
                .status
                .success()
        );
        assert!(
            run(&["change", "new", "--title", "Test", "--id", ID])
                .status
                .success()
        );
        let digest = || {
            let src = fs::read_to_string(root.join(&file)).unwrap();
            let doc = if ext == "md" {
                vibe_specdoc::from_markdown(&src)
            } else {
                vibe_specdoc::from_xml(&src)
            }
            .unwrap();
            vibe_specdoc::unit_digest(&doc.sections[0])
        };
        let original = digest();
        let dir = root.join("vibevm/vibespecs/changes").join(ID);
        let delta = dir.join("delta.toml");
        let op = |args: &[&str], code| {
            report(
                run(&[&["--json", "change", "op"][..], args, &["--change", ID]].concat()),
                code,
            )
        };
        let old_payload = "payload/op-001.xml";
        let envelope = |operation, diagnostics| json!({"protocol":"vibe-change-op/1","change":ID,"operation":operation,"diagnostics":diagnostics});
        assert_eq!(
            op(&["retext", "--target", LIVE], 0),
            envelope(
                json!({"id":"op-001","class":"retext","target":LIVE,"payload":old_payload}),
                json!([])
            )
        );
        let immutable = fs::read(dir.join(old_payload)).unwrap();
        let (prefix, suffix) = if ext == "md" {
            (
                format!(
                    "schema=1\noperation=[{{id='op-001', class='retext', target='{LIVE}', payload='{old_payload}'}}, # keep ],\n"
                ),
                "] # EOF",
            )
        } else {
            (
                format!("# keep\n{}", fs::read_to_string(&delta).unwrap()),
                "",
            )
        };
        fs::write(&delta, format!("{prefix}{suffix}")).unwrap();
        for (i, (class, target, flags, extra, base, warning)) in [
            (
                "add",
                FREE,
                &["--parent", DOC, "--title", "New"][..],
                json!({"parent":DOC}),
                Some("absent"),
                None,
            ),
            (
                "replace",
                LIVE,
                &["--from-current"],
                json!({}),
                Some(original.as_str()),
                None,
            ),
            (
                "retext",
                LIVE,
                &[],
                json!({}),
                Some(original.as_str()),
                None,
            ),
            (
                "rename",
                LIVE,
                &["--to-key", "RENAMED"],
                json!({"to_key":"RENAMED"}),
                Some(original.as_str()),
                None,
            ),
            (
                "move",
                LIVE,
                &["--parent", DOC],
                json!({"parent":DOC}),
                Some(original.as_str()),
                None,
            ),
            (
                "remove",
                LIVE,
                &["--reason", "old"],
                json!({"reason":"old"}),
                Some(original.as_str()),
                None,
            ),
            (
                "add",
                LIVE,
                &["--parent", DOC, "--title", "Taken"],
                json!({"parent":DOC}),
                None,
                Some("target-exists"),
            ),
            ("remove", FREE, &[], json!({}), None, Some("target-missing")),
        ]
        .into_iter()
        .enumerate()
        {
            let id = format!("op-{:03}", i + 2);
            let mut row = extra;
            row["id"] = json!(id);
            row["class"] = json!(class);
            row["target"] = json!(target);
            if let Some(base) = base {
                row["base"] = json!(base);
            }
            if matches!(class, "add" | "retext" | "replace") {
                row["payload"] = json!(format!("payload/{id}.xml"));
            }
            let r = op(
                &[&[class, "--pin", "--target", target][..], flags].concat(),
                0,
            );
            let diagnostics = if let Some(code) = warning {
                let d = &r["diagnostics"][0];
                assert!(d["message"].as_str().is_some_and(|s| !s.is_empty()));
                assert!(d["fix"].as_str().is_some_and(|s| !s.is_empty()));
                json!([{"code":code,"severity":"warning","address":target,"file":file,"start_line":null,"end_line":null,"message":d["message"],"fix":d["fix"]}])
            } else {
                json!([])
            };
            assert_eq!(r, envelope(row, diagnostics));
            let bytes = fs::read_to_string(&delta).unwrap();
            assert!(bytes.starts_with(&prefix) && bytes.ends_with(suffix));
            assert_eq!(fs::read(dir.join(old_payload)).unwrap(), immutable);
        }
        let before = fs::read_to_string(&delta).unwrap();
        let refusal = op(&["replace", "--target", FREE, "--from-current", "--pin"], 1);
        let d = &refusal["diagnostics"][0];
        assert_eq!(refusal, envelope(json!({}), json!([d])));
        assert_eq!(d["code"], "target-missing");
        assert_eq!(d["severity"], "error");
        assert!(d["fix"].is_string());
        assert_eq!(fs::read_to_string(&delta).unwrap(), before);
        assert!(!dir.join("payload/op-010.xml").exists());
        let pin = |extra: &[&str]| {
            report(
                run(&[&["--json", "change", "pin", ID][..], extra].concat()),
                0,
            )
        };
        let pinned = pin(&[]);
        assert_eq!(
            pinned["operations"][0],
            json!({"id":"op-001","before":null,"after":original})
        );
        assert_eq!(pinned["operations"][1]["before"], "absent");
        let states = &pinned["operations"].as_array().unwrap()[2..7];
        assert!(
            states
                .iter()
                .all(|r| r["before"] == original && r["after"] == original)
        );
        assert!(
            pinned["operations"].as_array().unwrap()[7..]
                .iter()
                .all(|r| r["after"].is_null())
        );
        let before_refresh = fs::read_to_string(&delta).unwrap();
        let source = fs::read_to_string(root.join(&file))
            .unwrap()
            .replace("Payments", "Transfers");
        fs::write(root.join(&file), source).unwrap();
        let revised = digest();
        assert_ne!(original, revised);
        let refreshed = pin(&["--refresh"]);
        assert_eq!(
            refreshed["operations"][2],
            json!({"id":"op-003","before":original,"after":revised})
        );
        assert_eq!(
            fs::read_to_string(&delta).unwrap(),
            before_refresh.replace(&original, &revised)
        );
    }
}
