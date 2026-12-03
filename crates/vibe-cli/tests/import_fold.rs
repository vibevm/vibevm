//! A product answer is verified before enrollment or session allocation.
#![cfg(unix)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
const VIBE: &str = env!("CARGO_BIN_EXE_vibe");
const DOC: &str = "spec://org.acme/demo/domain";
const TARGET: &str = "spec://org.acme/demo/domain#Idle_timeout";
const LIVE: &str = "openspec/specs/session/spec.md";
const ARCHIVE: &str =
    "openspec/changes/archive/2026-11-30-shorten-idle-timeout/specs/session/spec.md";
const SESSION: &str = include_str!(
    "../../vibe-dialect/tests/corpus/openspec/2.2/lost-update/input/specs/session/spec.md"
);
const SHORTEN: &str = include_str!(
    "../../vibe-dialect/tests/corpus/openspec/2.2/lost-update/input/changes/ten-minutes/specs/session/spec.md"
);
const REQUEST: &str = "requests/import.json";
fn hex(b: &[u8]) -> String {
    b.iter().map(|n| format!("{n:02x}")).collect()
}
fn put(root: &Path, path: &str, data: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn cmd(root: &Path, home: &Path, program: &str, args: &[&str], code: i32) -> Vec<u8> {
    let o = Command::new(program)
        .current_dir(root)
        .env("HOME", home)
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(code), "{args:?}: {o:?}");
    o.stdout
}
struct Fixture {
    root: PathBuf,
    home: PathBuf,
    key: Ed25519KeyPair,
}
const FILE: &str = "vibevm/vibespecs/domain.xml";
const PRINCIPLE: &str = ".specify/memory/constitution.md";
impl Fixture {
    fn wf(&self, args: &[&str], code: i32) -> Value {
        serde_json::from_slice(&cmd(
            &self.root,
            &self.home,
            VIBE,
            &[&["--json", "workflow"][..], args].concat(),
            code,
        ))
        .unwrap()
    }
    fn git(&self, args: &[&str]) {
        cmd(&self.root, &self.home, "git", args, 0);
    }
    fn commit(&self) {
        self.git(&["add", "."]);
        self.git(&[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "base",
        ]);
    }
    fn new(temp: &Path) -> Self {
        let root = temp.join("demo");
        fs::create_dir(&root).unwrap();
        let home = temp.join("home");
        let key = Ed25519KeyPair::from_seed_unchecked(&[81; 32]).unwrap();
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
            .unwrap()
        }
        Self { root, home, key }
    }
    fn enroll(&self) {
        let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
        cmd(
            &self.root,
            &self.home,
            VIBE,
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
                registry.to_str().unwrap(),
            ],
            0,
        );
        put(&self.root, ".gitignore", ".vibe/\nrequests/\n");
    }
    fn preview(&self) -> (Value, Value) {
        let view = self.wf(&["diagnose"], 0);
        let p = view["domains"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|r| r.get("import_preview"))
            .unwrap()
            .clone();
        (view["project_binding"].clone(), p)
    }
    fn inputs(&self, norm: bool) {
        if norm {
            fs::create_dir_all(self.root.join("specs")).unwrap();
            put(
                &self.root,
                PRINCIPLE,
                "# Constitution\n\n## Core Principles\n\n### I. Idle timeout\n\nRecord the reason for every timeout.\n",
            );
        } else {
            put(&self.root, LIVE, SESSION);
            put(&self.root, ARCHIVE, SHORTEN)
        }
        let (_, preview) = self.preview();
        let maps=preview["candidates"].as_array().unwrap().iter().filter(|r|r["source_id"]=="Idle_timeout").map(|r|json!({"source_path":r["source_path"],"source_id":"Idle_timeout","locator":r["locator"],"origin_space":r["origin_space"],"target":TARGET,"input":"idle","expected_output":"expire"})).collect::<Vec<_>>();
        assert_eq!(maps.len(), if norm { 1 } else { 2 });
        put(
            &self.root,
            if norm {
                "observations/import.json"
            } else {
                "openspec/observations/import.json"
            },
            &json!({"schema":1,"document":DOC,"mappings":maps,"witnesses":[]}).to_string(),
        );
    }
    fn signed(&self) {
        let (binding, p) = self.preview();
        let r = p["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["mapping"] == "proposed")
            .unwrap();
        let frame = json!([
            "vibe-workflow-selection-v1",
            binding,
            "import",
            p["domain"],
            TARGET,
            r["locator"],
            r["origin_space"],
            p["preview_sha256"],
            p["subject_revision"],
            TARGET,
            "Accept the live unit"
        ]);
        let selection = json!({"locator":r["locator"],"origin_space":r["origin_space"],"preview_sha256":p["preview_sha256"],"subject_revision":p["subject_revision"],"answer":TARGET,"rationale":"Accept the live unit","signer_id":"owner","signature_hex":hex(self.key.sign(&serde_json::to_vec(&frame).unwrap()).as_ref())});
        put(&self.root,REQUEST,&json!({"schema":1,"action":"promote","domain":p["domain"],"target":TARGET,"selection":selection}).to_string())
    }
    fn start(&self, level: &str, code: i32) -> Value {
        let mut cmd = vec![
            "start",
            "--track",
            "import",
            "--creation-key",
            "test",
            "--request",
            REQUEST,
        ];
        if !level.is_empty() {
            cmd.extend(["--control-level", level]);
        }
        self.wf(&cmd, code)
    }
    fn ack(&self, v: &Value, e: Value, code: i32) -> Value {
        let file = self.home.join("e.json");
        fs::write(&file, e.to_string()).unwrap();
        self.wf(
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
    }
    fn argv(&self, line: &str) -> Value {
        let args: Vec<String> = serde_json::from_str(line).unwrap();
        assert_eq!(args[0], "vibe");
        let mut cmdline = vec!["--json"];
        cmdline.extend(args[1..].iter().map(String::as_str));
        serde_json::from_slice(&cmd(&self.root, &self.home, VIBE, &cmdline, 0)).unwrap()
    }
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS"
)]
fn selected_schema_uses_pinned_fold() {
    const SOURCES: [(&str, &str); 6] = [
        (
            "orders.openapi.json",
            r#"{"openapi":"3.0.3","paths":{"/orders":{"get":{"operationId":"listOrders"}}}}"#,
        ),
        (
            "orders.schema.json",
            r#"{"properties":{"sku":{"type":"string"}}}"#,
        ),
        ("orders.proto", "message Order { string id = 1; }"),
        (
            "orders.sql",
            "CREATE TABLE orders (id INTEGER PRIMARY KEY, extra TEXT);",
        ),
        (
            ".kiro/specs/orders/requirements.md",
            "REQ-1: WHEN empty, the service SHALL reject it.\n",
        ),
        (".kiro/steering/orders.md", "Prefer clear messages.\n"),
    ];
    for (index, id, csv) in [
        (
            0,
            "GET /orders",
            "specification,implementation,verification",
        ),
        (1, "sku", "specification,external"),
        (2, "Order.id", "specification"),
        (3, "orders.id", "specification,external"),
        (4, "REQ-1", "implementation,verification"),
        (5, "", "decision"),
    ] {
        let t = tempfile::tempdir().unwrap();
        let f = Fixture::new(t.path());
        f.enroll();
        for (path, body) in SOURCES {
            put(&f.root, path, body);
        }
        let (_, preview) = f.preview();
        let row = if index == 5 {
            &preview["context"][0]
        } else {
            preview["candidates"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["source_id"] == id)
                .unwrap()
        };
        let mut map = json!({"locator":row["locator"],"source_id":row["source_id"],"origin_space":row["origin_space"],"source_path":row["source_path"],"target":TARGET,"input":"","expected_output":""});
        if index != 4 {
            map["requires"] = json!(csv);
        }
        let external = csv == "specification,external";
        if external {
            map["ref"] = json!("owner-contract");
        }
        put(
            &f.root,
            "observations/import.json",
            &json!({"schema":1,"document":DOC,"mappings":[map],"witnesses":[]}).to_string(),
        );
        let native = |args: &[&str], code| cmd(&f.root, &f.home, VIBE, args, code);
        native(&["spec", "new", "domain.xml", "--title", "Domain"], 0);
        f.git(&["init", "-q"]);
        f.commit();
        let (_, preview) = f.preview();
        let mapped = preview["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["mapping"] == "proposed")
            .unwrap();
        assert_eq!(mapped["requires"], csv);
        assert_eq!(mapped["status"], "spec/done");
        assert_eq!(mapped["ref"], map["ref"]);
        f.signed();
        let start = f.start("yolo", 0);
        let made = f.argv(start["prompt"]["body"].as_str().unwrap());
        let change = made["change_id"].as_str().unwrap();
        let stage = f.ack(&start, json!({"change_id":change}), 0);
        let (_, content) = stage["prompt"]["body"]
            .as_str()
            .unwrap()
            .split_once('\n')
            .unwrap();
        let (argv, payload) = content.split_once('\n').unwrap();
        f.argv(argv);
        let path = format!("vibevm/vibespecs/changes/{change}/payload/op-import.xml");
        let attr = format!("requires=\"{csv}\"");
        assert!(payload.contains(&attr) && payload.contains("status=\"spec/done\""));
        assert_eq!(payload.contains("ref=\"owner-contract\""), external);
        assert_eq!(payload.contains("audience=\"agent\""), index == 5);
        assert!(!payload.contains("extra TEXT"));
        assert_eq!(payload.contains("Prefer clear messages."), index == 5);
        let before = fs::read(f.root.join(FILE)).unwrap();
        let observe = json!({"observe":true});
        if external {
            for bad in [
                payload.replace(" ref=\"owner-contract\"", ""),
                payload.replace(csv, "external,specification"),
            ] {
                put(&f.root, &path, &bad);
                f.ack(&stage, observe.clone(), 1);
                native(&["change", "apply", change], 1);
                assert_eq!(fs::read(f.root.join(FILE)).unwrap(), before);
            }
        }
        put(&f.root, &path, payload);
        let plan = f.ack(&stage, observe.clone(), 0);
        assert_eq!(plan["step_id"], "plan-import");
        let oid = preview["subject_revision"].as_str().unwrap();
        for verb in ["review", "check"] {
            native(&["change", verb, change, "--against", oid], 0);
        }
        native(&["change", "apply", change, "--plan-only"], 0);
        let apply = f.ack(&plan, observe.clone(), 0);
        native(&["change", "apply", change], 0);
        let folded = fs::read_to_string(f.root.join(FILE)).unwrap();
        assert!(folded.contains(&attr) && folded.contains("status=\"spec/done\""));
        assert_eq!(folded.contains("ref=\"owner-contract\""), external);
        assert_eq!(folded.contains("Prefer clear messages."), index == 5);
        assert!(!folded.contains("extra TEXT"));
        let resolved: Value = serde_json::from_slice(&native(
            &[
                "--json",
                "units",
                "--space",
                "baseline",
                "--key",
                "Idle_timeout",
                "--address-prefix",
                TARGET,
            ],
            0,
        ))
        .unwrap();
        assert_eq!(resolved["units"].as_array().unwrap().len(), 1);
        assert_eq!(resolved["units"][0]["address"], TARGET);
        let close = f.ack(&apply, observe.clone(), 0);
        native(&["change", "close", change], 0);
        assert_eq!(f.ack(&close, observe, 0)["outcome"], "completed");
        for (path, body) in SOURCES {
            assert_eq!(fs::read_to_string(f.root.join(path)).unwrap(), body);
        }
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE")]
fn import_fold_requires_prerequisites_and_fresh_pins() {
    let t = tempfile::tempdir().unwrap();
    let f = Fixture::new(t.path());
    f.inputs(false);
    f.signed();
    assert_eq!(f.start("yolo", 1)["code"], "WF-PREREQUISITE-MISSING");
    assert!(!f.root.join("vibe.toml").exists());
    put(
        &f.root,
        "vibe.toml",
        "[project]\ngroup='org.acme'\nname='demo'\nversion='1.0.0'\n",
    );
    f.signed();
    assert_eq!(f.start("yolo", 1)["code"], "WF-PREREQUISITE-MISSING");
    assert!(!f.root.join(".git").exists());
    for (level, norm) in [
        ("strict", false),
        ("", false),
        ("yolo", false),
        ("yolo", true),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let f = Fixture::new(tmp.path());
        f.enroll();
        f.inputs(norm);
        f.git(&["init", "-q"]);
        f.signed();
        assert_eq!(f.start(level, 1)["code"], "WF-PREREQUISITE-MISSING");
        f.commit();
        f.signed();
        assert_eq!(f.start(level, 1)["code"], "WF-PREREQUISITE-MISSING");
        cmd(
            &f.root,
            &f.home,
            VIBE,
            &["spec", "new", "domain.xml", "--title", "Domain"],
            0,
        );
        assert_eq!(f.start(level, 1)["code"], "WF-PREREQUISITE-MISSING");
        f.commit();
        f.signed();
        let before = fs::read_to_string(f.root.join(FILE)).unwrap();
        let start = f.start(level, 0);
        let made = f.argv(start["prompt"]["body"].as_str().unwrap());
        let id = made["change_id"]
            .as_str()
            .unwrap_or_else(|| panic!("{made}"));
        let stage = f.ack(&start, json!({"change_id":id}), 0);
        let mut lines = stage["prompt"]["body"].as_str().unwrap().splitn(3, '\n');
        lines.next();
        f.argv(lines.next().unwrap());
        let payload = lines.next().unwrap();
        let dir = format!("vibevm/vibespecs/changes/{id}");
        let path = format!("{dir}/payload/op-import.xml");
        let requires = if norm {
            "specification"
        } else {
            "implementation,verification"
        };
        let attr = format!(" requires=\"{requires}\"");
        assert!(payload.contains(&attr), "{payload}");
        let native = |args: &[&str], code| cmd(&f.root, &f.home, VIBE, args, code);
        let apply = ["change", "apply", id];
        let plan = ["change", "apply", id, "--plan-only"];
        let observe = json!({"observe":true});
        for bad in [
            payload.replace(&attr, ""),
            payload.replace(&attr, " requires=\"\""),
            payload.replace(&attr, " requires=\"unknown\""),
            payload.replace(&attr, " requires=\"verification,implementation\""),
            payload.replace("spec/done", "spec/invalid"),
            payload.replace("spec/done", "spec/void"),
        ] {
            put(&f.root, &path, &bad);
            f.ack(&stage, observe.clone(), 1);
            native(&apply, 1);
            assert_eq!(fs::read_to_string(f.root.join(FILE)).unwrap(), before);
        }
        put(&f.root, &path, payload);
        assert!(
            fs::read_to_string(f.root.join(&dir).join("delta.toml"))
                .unwrap()
                .contains("absent")
        );
        let gate = f.ack(&stage, observe.clone(), 0);
        assert_eq!(gate["prompt"]["gate_class"], "architectural");
        if level != "yolo" {
            assert_eq!(gate["outcome"], "awaiting-owner");
            native(&apply, 1);
            assert_eq!(
                f.ack(&gate, observe.clone(), 1)["code"],
                "WF-APPROVAL-REQUIRED"
            );
            continue;
        }
        assert_eq!(gate["step_id"], "plan-import");
        let oid =
            String::from_utf8(cmd(&f.root, &f.home, "git", &["rev-parse", "HEAD"], 0)).unwrap();
        for verb in ["review", "check"] {
            native(&["change", verb, id, "--against", oid.trim()], 0);
        }
        native(&apply, 1);
        // An issued plan prompt is not a lease on either the working bytes or the Git target.
        put(&f.root, &path, &payload.replace("spec/done", "impl/done"));
        native(&plan, 1);
        assert_eq!(
            f.ack(&gate, observe.clone(), 1)["code"],
            "WF-STALE-APPROVAL"
        );
        put(&f.root, &path, payload);
        native(&plan, 0);
        assert_eq!(fs::read_to_string(f.root.join(FILE)).unwrap(), before);
        let authorized = f.ack(&gate, observe.clone(), 0);
        put(&f.root, FILE, &before.replace("Domain", "Other"));
        native(&apply, 1);
        assert_eq!(
            fs::read_to_string(f.root.join(FILE)).unwrap(),
            before.replace("Domain", "Other")
        );
        put(&f.root, FILE, &before);
        put(&f.root, &path, &payload.replace("spec/done", "impl/done"));
        native(&apply, 1);
        put(&f.root, &path, payload);
        f.git(&[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-qm",
            "advance",
        ]);
        native(&apply, 1);
        f.git(&["checkout", "--detach", oid.trim()]);
        assert_eq!(fs::read_to_string(f.root.join(FILE)).unwrap(), before);
        let g = authorized["generation"].as_u64().unwrap();
        let sid = authorized["session_id"].as_str().unwrap();
        let effects = f
            .root
            .join(format!(".vibe/workflows/{sid}/generations/{g}/effects"));
        let receipt = fs::read_dir(effects)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path()
            .join("receipt.json");
        let bytes = fs::read(&receipt).unwrap();
        let r: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(r["provenance"], "auto-yolo");
        fs::remove_file(&receipt).unwrap();
        native(&apply, 1);
        fs::write(&receipt, &bytes).unwrap();
        assert_eq!(fs::read_to_string(f.root.join(FILE)).unwrap(), before);
        native(&apply, 0);
        let after = fs::read_to_string(f.root.join(FILE)).unwrap();
        assert!(after.contains(&attr) && after.contains("status=\"spec/done\""));
        let resolved: Value = serde_json::from_slice(&native(
            &[
                "--json",
                "units",
                "--space",
                "baseline",
                "--key",
                "Idle_timeout",
                "--address-prefix",
                TARGET,
            ],
            0,
        ))
        .unwrap();
        assert_eq!(resolved["units"].as_array().unwrap().len(), 1, "{resolved}");
        assert_eq!(resolved["units"][0]["address"], TARGET);
        let close = f.ack(&authorized, observe.clone(), 0);
        native(&["change", "close", id], 0);
        assert_eq!(f.ack(&close, observe.clone(), 0)["outcome"], "completed");
        if !norm {
            assert_eq!(fs::read_to_string(f.root.join(LIVE)).unwrap(), SESSION);
            assert_eq!(fs::read_to_string(f.root.join(ARCHIVE)).unwrap(), SHORTEN);
        }
        assert!(!f.root.join(".vibe/trust").exists());
    }
}
