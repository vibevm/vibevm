#![cfg(target_os = "linux")]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY");
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use vibe_workflow::state::sha256;
const REQUEST: &str = "requests/adopt.json";
const TARGET: &str = "spec://org.acme/demo/domain#EmptyOrder";
const FILE: &str = "vibevm/vibespecs/domain.xml";
const BEHAVIOR: &str = "orders/behavior.py";
fn put(root: &Path, path: &str, data: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY"
)]
fn selection_is_not_confirmation_or_a_passing_build() {
    for (level, req_kind) in [
        ("strict", "divergence"),
        ("", "divergence"),
        ("yolo", "divergence"),
        ("yolo", "decision"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("project");
        let home = tmp.path().join("home");
        fs::create_dir(&root).unwrap();
        let key = Ed25519KeyPair::from_seed_unchecked(&[23; 32]).unwrap();
        let hex = |b: &[u8]| b.iter().map(|n| format!("{n:02x}")).collect::<String>();
        let pin = ".vibe/trust/workflow-signers.toml";
        put(
            &home,
            pin,
            &format!(
                "schema=1\n[[signers]]\nid='owner'\npublic_key_hex='{}'\n",
                hex(key.public_key().as_ref())
            ),
        );
        for path in ["", ".vibe", ".vibe/trust", pin] {
            fs::set_permissions(
                home.join(path),
                fs::Permissions::from_mode(if path == pin { 0o600 } else { 0o700 }),
            )
            .unwrap();
        }
        let cmd = |exe: &str, args: &[&str], code| {
            let o = Command::new(exe)
                .current_dir(&root)
                .env("HOME", &home)
                .env("VIBE_SETTINGS", home.join("settings"))
                .env("VIBE_NO_DEFAULT_REGISTRY", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args(args)
                .output()
                .unwrap();
            assert_eq!(
                o.status.code(),
                Some(code),
                "{args:?}: {} {}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            String::from_utf8(o.stdout).unwrap()
        };
        let cli = |args: &[&str], code| -> Value {
            serde_json::from_str(&cmd(
                env!("CARGO_BIN_EXE_vibe"),
                &[&["--json"][..], args].concat(),
                code,
            ))
            .unwrap()
        };
        let wf = |args: &[&str], code| cli(&[&["workflow"][..], args].concat(), code);
        let start = |code| {
            let mut a = vec![
                "start",
                "--track",
                "adopt",
                "--creation-key",
                "orders",
                "--request",
                REQUEST,
            ];
            if !level.is_empty() {
                a.extend(["--control-level", level]);
            }
            wf(&a, code)
        };
        let behavior = "import sys\nprint('stored' if sys.argv[1]=='empty' else 'invalid')\n";
        let inputs = |rev: Value| {
            put(&root, BEHAVIOR, behavior);
            let raw = cmd("python3", &["-I", BEHAVIOR, "empty"], 0);
            let manual = if req_kind == "decision" {
                "stored"
            } else {
                "rejected"
            };
            let doc = format!("empty: {manual}\n");
            put(&root, "orders/manual.md", &doc);
            let path = "orders/observations/run.txt";
            put(&root, path, &raw);
            let run = json!({"schema":1,"subject_revision":rev,"implementation_path":BEHAVIOR,"input":"empty","exit_code":0,"stdout_path":path,"stdout_sha256":sha256(raw.as_bytes()),"document_sha256":sha256(doc.as_bytes())});
            put(&root, "orders/observations/run.json", &run.to_string());
            let mut row = json!({"subject_revision":rev,"source_locator":"orders/manual.md:L1","input":"empty","claim":"Empty orders","documented_output":manual,"observed_output":"stored","suspected_bug":"lost order","evidence_refs":[path]});
            if req_kind == "decision" {
                row["proposed"] =
                    json!({"status":"spec/done","requires":"decision","audience":"user"});
            }
            put(
                &root,
                "orders/observations/input.json",
                &json!({"schema":1,"rows":[row]}).to_string(),
            );
        };
        let answer = if req_kind == "decision" {
            "stored"
        } else {
            "rejected"
        };
        let rationale = "Reject empty orders without storing them.";
        let signed = |answer: &str, domain: &str| {
            let d = wf(&["diagnose"], 0);
            let p = d["domains"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["domain"] == "orders")
                .unwrap()["adopt_preview"]
                .clone();
            assert_eq!(p["outcome"], "no norm yet");
            let row = &p["claims"][0];
            let frame = json!([
                "vibe-workflow-selection-v1",
                d["project_binding"],
                "adopt",
                domain,
                TARGET,
                row["source_locator"],
                row["origin_space"],
                p["preview_sha256"],
                p["subject_revision"],
                answer,
                rationale
            ]);
            let r = json!({"schema":1,"action":"promote","domain":domain,"target":TARGET,"selection":{"locator":row["source_locator"],"origin_space":row["origin_space"],"subject_revision":p["subject_revision"],"preview_sha256":p["preview_sha256"],"answer":answer,"rationale":rationale,"signer_id":"owner","signature_hex":hex(key.sign(&serde_json::to_vec(&frame).unwrap()).as_ref())}});
            put(&root, REQUEST, &r.to_string());
            (r, p)
        };
        inputs(Value::Null);
        let index = root.join("orders/observations/input.json");
        let original = fs::read(&index).unwrap();
        assert_eq!(start(1)["code"], "WF-MISSING-SELECTION");
        for (a, d) in [("", "orders"), ("invented", "orders"), (answer, "billing")] {
            signed(a, d);
            assert_eq!(start(1)["code"], "WF-MISSING-SELECTION");
        }
        let (mut r, _) = signed(answer, "orders");
        r["selection"]["signature_hex"] = json!("");
        put(&root, REQUEST, &r.to_string());
        assert_eq!(start(1)["code"], "WF-MISSING-SELECTION");
        signed(answer, "orders");
        assert_eq!(start(1)["code"], "WF-PREREQUISITE-MISSING");
        assert_eq!(fs::read(index).unwrap(), original);
        assert!(
            !root.join(".git").exists()
                && !root.join("vibe.toml").exists()
                && !root.join(".vibe/workflows").exists()
        );
        // Explicit setup, independent of signed product selection.
        let reg = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
        cmd(
            env!("CARGO_BIN_EXE_vibe"),
            &[
                "--offline",
                "init",
                ".",
                "--name",
                "demo",
                "--group",
                "org.acme",
                "--from-flow",
                "org.vibevm.world/vibesdd@=1.0.15",
                "--registry",
                reg.to_str().unwrap(),
            ],
            0,
        );
        cli(&["spec", "new", "domain.xml", "--title", "Domain"], 0);
        put(&root, ".gitignore", ".vibe/\nrequests/\n");
        put(&root, "billing/manual.md", "unchanged\n");
        cmd("git", &["init", "-q"], 0);
        cmd("git", &["add", "."], 0);
        cmd(
            "git",
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "base",
            ],
            0,
        );
        assert_eq!(start(1)["code"], "WF-MISSING-SELECTION");
        let oid = cmd("git", &["rev-parse", "HEAD"], 0);
        inputs(json!(oid.trim()));
        let wire = root.join("orders/observations/input.json");
        let saved = fs::read(&wire).unwrap();
        for attrs in [
            json!({"status":"spec/done","requires":"unclassified"}),
            json!({"status":"spec/void","requires":"decision"}),
        ] {
            let mut input: Value = serde_json::from_slice(&saved).unwrap();
            input["rows"][0]["proposed"] = attrs;
            fs::write(&wire, input.to_string()).unwrap();
            signed(answer, "orders");
            assert_eq!(start(1)["code"], "WF-INVALID-STATE");
            assert!(!root.join(".vibe/workflows").exists());
        }
        fs::write(wire, saved).unwrap();
        let (_, preview) = signed(answer, "orders");
        let before = fs::read(root.join(FILE)).unwrap();
        let ack = |v: &Value, e: Value, code| {
            let file = home.join("ack.json");
            fs::write(&file, e.to_string()).unwrap();
            wf(
                &[
                    "next",
                    "--session",
                    v["session_id"].as_str().unwrap(),
                    "--ack",
                    v["step_id"].as_str().unwrap(),
                    "--issued-generation",
                    &v["generation"].to_string(),
                    "--evidence",
                    file.to_str().unwrap(),
                ],
                code,
            )
        };
        let argv = |s: &str| {
            let args: Vec<String> = serde_json::from_str(s).unwrap();
            cli(&args[1..].iter().map(String::as_str).collect::<Vec<_>>(), 0)
        };
        let start = start(0);
        let made = argv(start["prompt"]["body"].as_str().unwrap());
        let id = made["change_id"].as_str().unwrap();
        let dir = format!("vibevm/vibespecs/changes/{id}");
        let old = "schema=1\n[[items]]\nid='work-observe'\ntouches=['prior.json']\n";
        put(&root, &format!("{dir}/work.toml"), old);
        put(&root, &format!("{dir}/prior.json"), "prior");
        let mut selected = json!({"schema":1,"cohort":"orders","subject_revision":preview["subject_revision"],"claims":[preview["claims"][0]],"outcome":"no norm yet"});
        selected.sort_all_objects();
        let colliding = format!(
            "{dir}/observations/sidecar-{}.json",
            sha256(&serde_json::to_vec(&selected).unwrap())
        );
        put(&root, &colliding, "not the selected bytes");
        assert_eq!(
            ack(&start, json!({"change_id":id}), 1)["code"],
            "WF-INVALID-STATE"
        );
        assert_eq!(
            fs::read_to_string(root.join(&dir).join("work.toml")).unwrap(),
            old
        );
        assert!(!root.join(&dir).join("delta.toml").exists());
        fs::remove_file(root.join(colliding)).unwrap();
        let stage = ack(&start, json!({"change_id":id}), 0);
        let work = fs::read_to_string(root.join(&dir).join("work.toml")).unwrap();
        assert!(work.starts_with(old));
        let graph = vibe_core::manifest::change::WorkGraph::parse_documents(&[&work]).unwrap();
        let item = graph.items().find(|r| r.id != "work-observe").unwrap();
        let path = &item.touches[0];
        let side = fs::read(root.join(path)).unwrap();
        assert_eq!(
            path,
            &format!("{dir}/observations/sidecar-{}.json", sha256(&side))
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&side).unwrap()["claims"],
            preview["claims"]
        );
        assert_eq!(
            fs::read(root.join(&dir).join("prior.json")).unwrap(),
            b"prior"
        );
        let mut lines = stage["prompt"]["body"].as_str().unwrap().splitn(3, '\n');
        lines.next();
        argv(lines.next().unwrap());
        let payload = lines.next().unwrap();
        put(&root, &format!("{dir}/payload/op-import.xml"), payload);
        let observe = json!({"observe":true});
        let gate = ack(&stage, observe.clone(), 0);
        if level != "yolo" {
            assert_eq!(gate["outcome"], "awaiting-owner");
            assert_eq!(gate["prompt"]["gate_class"], "architectural");
            cmd(env!("CARGO_BIN_EXE_vibe"), &["change", "apply", id], 1);
            continue;
        }
        assert_eq!(gate["step_id"], "build-adopt");
        let fx = root.join(format!(
            ".vibe/workflows/{}/generations/{}/effects",
            gate["session_id"].as_str().unwrap(),
            gate["generation"]
        ));
        let fx = fs::read_dir(fx).unwrap().next().unwrap().unwrap().path();
        let receipt: Value =
            serde_json::from_slice(&fs::read(fx.join("receipt.json")).unwrap()).unwrap();
        assert_eq!(receipt["provenance"], "auto-yolo");
        let manifest: Value =
            serde_json::from_slice(&fs::read(fx.join("effect_manifest.json")).unwrap()).unwrap();
        assert_eq!(
            manifest["selection"],
            sha256(&fs::read(root.join(REQUEST)).unwrap())
        );
        let last = if req_kind == "decision" {
            assert_eq!(preview["claims"][0]["proposed"]["terminal"], "terminal");
            assert!(payload.contains("requires=\"decision\""));
            gate
        } else {
            assert!(payload.contains("requires=\"implementation,verification\""));
            let fail = ack(&gate, observe.clone(), 0);
            assert_eq!(fail["outcome"], "repair-needed");
            cmd(env!("CARGO_BIN_EXE_vibe"), &["change", "apply", id], 1);
            assert_eq!(fs::read(root.join(FILE)).unwrap(), before);
            put(&root, BEHAVIOR, &behavior.replace("stored", "rejected"));
            fail
        };
        let plan = ack(&last, observe.clone(), 0);
        assert_eq!(plan["step_id"], "plan-import");
        let payload_path = format!("{dir}/payload/op-import.xml");
        for bad in [
            payload.replace("spec/done", "spec/void"),
            payload.replace("spec/done", "impl/done"),
        ] {
            put(&root, &payload_path, &bad);
            cmd(
                env!("CARGO_BIN_EXE_vibe"),
                &["change", "apply", id, "--plan-only"],
                1,
            );
            assert_eq!(fs::read(root.join(FILE)).unwrap(), before);
        }
        put(&root, &payload_path, payload);
        cli(&["change", "apply", id, "--plan-only"], 0);
        let apply = ack(&plan, observe.clone(), 0);
        assert_eq!(apply["step_id"], "apply-import");
        cli(&["change", "apply", id], 0);
        let close = ack(&apply, observe.clone(), 0);
        cli(&["change", "close", id], 0);
        assert_eq!(ack(&close, observe.clone(), 0)["step_id"], "next-cohort");
        assert_eq!(
            fs::read(root.join("billing/manual.md")).unwrap(),
            b"unchanged\n"
        );
        assert_eq!(
            cli(
                &[
                    "units",
                    "--space",
                    "baseline",
                    "--key",
                    "EmptyOrder",
                    "--address-prefix",
                    TARGET
                ],
                0
            )["units"][0]["address"],
            TARGET
        );
    }
}
