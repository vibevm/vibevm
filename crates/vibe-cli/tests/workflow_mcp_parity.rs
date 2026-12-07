//! The CLI's exact bytes, including refusals, are the oracle for workflow tools.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_mcp::{ServerContext, dispatch_one};

#[derive(Debug, PartialEq)]
enum Entry {
    Dir,
    File(Vec<u8>),
    Link(PathBuf),
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Entry> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(|item| {
            let e = item.unwrap();
            let v = if e.file_type().is_symlink() {
                Entry::Link(fs::read_link(e.path()).unwrap())
            } else if e.file_type().is_dir() {
                Entry::Dir
            } else {
                Entry::File(fs::read(e.path()).unwrap())
            };
            (e.path().strip_prefix(root).unwrap().to_owned(), v)
        })
        .collect()
}
struct Fixture {
    area: tempfile::TempDir,
    root: PathBuf,
    home: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let area = tempfile::tempdir().unwrap();
        let root = area.path().join("consumer");
        fs::create_dir(&root).unwrap();
        fs::write(area.path().join("sentinel"), b"not granted\n").unwrap();
        Self {
            area,
            root,
            home: tempfile::tempdir().unwrap(),
        }
    }
    #[cfg(target_os = "linux")]
    fn confined(&self) -> Command {
        let mut cmd = Command::new("bwrap");
        cmd.args(["--unshare-all", "--unshare-user", "--disable-userns"])
            .args(["--cap-drop", "ALL", "--die-with-parent"])
            .args(["--ro-bind", "/", "/"])
            .args(["--proc", "/proc", "--dev", "/dev", "--bind"])
            .arg(&self.root)
            .arg(&self.root)
            .arg("--chdir")
            .arg(&self.root)
            .arg(env!("CARGO_BIN_EXE_vibe"));
        cmd
    }
    fn cli(&self, args: &[&str], code: i32) -> Vec<u8> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        #[cfg(target_os = "linux")]
        if args.first() == Some(&"decide") {
            cmd = self.confined();
        }
        let out = cmd
            .current_dir(&self.root)
            .env("HOME", self.home.path())
            .env("VIBE_SETTINGS", self.home.path().join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_INVOKED_BY")
            .env_remove("VIBE_UNATTENDED")
            .args(["--json", "workflow"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
        out.stdout.strip_suffix(b"\n").unwrap().to_vec()
    }
    fn call(&self, verb: &str, args: Value) -> Value {
        let ctx = ServerContext::with_store_root(&self.root, self.home.path().join("store"));
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":format!("workflow_{verb}"),"arguments":args}});
        #[cfg(target_os = "linux")]
        if verb == "decide" {
            let mut cmd = assert_cmd::Command::from_std(self.confined());
            cmd.args(["--offline", "mcp", "serve", "--path"])
                .arg(&self.root);
            cmd.env("HOME", self.home.path())
                .write_stdin(format!("{request}\n"));
            let out = cmd.output().unwrap();
            assert!(out.status.success(), "{out:?}");
            return serde_json::from_slice::<Value>(&out.stdout).unwrap()["result"].clone();
        }
        let response: Value =
            serde_json::from_str(&dispatch_one(ctx, &request.to_string()).unwrap()).unwrap();
        response["result"].clone()
    }
    fn paired(&self, cli: &[&str], args: Value, refusal: Option<&str>) -> Value {
        // Both readers see the same inode identities; a successful read needs no restoration.
        let before = snapshot(self.area.path());
        let bytes = self.cli(cli, i32::from(refusal.is_some()));
        assert_eq!(
            before,
            snapshot(self.area.path()),
            "CLI wrote during {cli:?}"
        );
        let report = self.compare(cli[0], args, &bytes, refusal);
        assert_eq!(
            before,
            snapshot(self.area.path()),
            "MCP wrote during {cli:?}"
        );
        report
    }
    fn compare(&self, verb: &str, args: Value, bytes: &[u8], refusal: Option<&str>) -> Value {
        let report: Value = serde_json::from_slice(bytes).unwrap();
        let result = self.call(verb, args);
        assert_eq!(result["isError"], refusal.is_some(), "{result}");
        assert_eq!(
            result["content"][0]["text"].as_str().unwrap().as_bytes(),
            bytes
        );
        assert_eq!(result["structuredContent"], report);
        if let Some(code) = refusal {
            assert_eq!(report["code"], code);
        }
        report
    }
    fn unsafe_call(&self, verb: &str, args: Value) {
        let before = snapshot(self.area.path());
        let result = self.call(verb, args);
        assert_eq!(result["isError"], true);
        assert_eq!(
            result["content"][0]["text"],
            r#"{"code":"WF-UNSAFE-PATH","details":null,"ok":false}"#
        );
        assert_eq!(
            result["structuredContent"],
            json!({"code":"WF-UNSAFE-PATH","details":null,"ok":false})
        );
        assert_eq!(before, snapshot(self.area.path()));
    }
    fn malformed(&self, verb: &str, args: Value, member: &str) {
        let before = snapshot(self.area.path());
        let result = self.call(verb, args);
        assert_eq!(result["isError"], true);
        assert!(result.get("structuredContent").is_none());
        assert!(
            result["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(member),
            "{result}"
        );
        assert_eq!(before, snapshot(self.area.path()));
    }
    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(&self.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.home.path().join("gitconfig"))
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }
    fn init(&self) {
        fs::write(
            self.root.join("vibe.toml"),
            "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
        )
        .unwrap();
        fs::write(self.root.join(".gitignore"), ".vibe/\n").unwrap();
        for args in [
            &["init", "-q"][..],
            &["add", "."],
            &["commit", "-qm", "parity"],
        ] {
            self.git(args);
        }
    }
    fn start(&self) -> String {
        self.init();
        let v: Value = serde_json::from_slice(&self.cli(
            &["start", "--track", "bridge", "--creation-key", "parity"],
            0,
        ))
        .unwrap();
        v["session_id"].as_str().unwrap().into()
    }
}
// Translate only the test input, never either result.
#[cfg(target_os = "linux")]
fn argv(verb: &str, a: &Value) -> Vec<String> {
    let mut args = vec![verb.to_owned()];
    for (k, v) in a.as_object().unwrap() {
        args.push(format!("--{}", k.replace('_', "-")));
        if let Some(s) = v.as_str() {
            args.push(s.to_owned());
        } else if !v.is_boolean() {
            args.push(v.to_string());
        }
    }
    args
}
#[cfg(target_os = "linux")]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE")]
fn seven_tools_match_cli_bytes_and_authority() {
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };
    use std::os::unix::fs::{PermissionsExt, symlink};
    use vibe_workflow::{
        decision::EffectManifest,
        model::{
            ApprovalProvenance::HumanConfirmed, ControlLevel::Strict, GateClass::Architectural,
        },
    };
    let f = Fixture::new();
    f.init();
    fs::create_dir_all(f.root.join("vibevm/workflows")).unwrap();
    let paired = |verb, a: Value, err| {
        let v = argv(verb, &a);
        f.paired(&v.iter().map(String::as_str).collect::<Vec<_>>(), a, err)
    };
    let cli = |verb, a: &Value| {
        let v = argv(verb, a);
        f.cli(&v.iter().map(String::as_str).collect::<Vec<_>>(), 0)
    };
    paired("diagnose", json!({}), None);
    paired("slop", json!({}), None);
    paired(
        "start",
        json!({"track":"import","creation_key":"pilot"}),
        Some("WF-MISSING-SELECTION"),
    );
    let a = json!({"track":"bridge","creation_key":"pilot","control_level":"strict"});
    let pristine = snapshot(f.area.path());
    let bytes = cli("start", &a);
    fs::remove_dir_all(f.root.join(".vibe")).unwrap();
    assert_eq!(snapshot(f.area.path()), pristine);
    let start = f.compare("start", a, &bytes, None);
    let id = start["session_id"].as_str().unwrap();
    let session = json!({"session":id});
    paired("status", session.clone(), None);
    paired("next", session.clone(), None);
    let mut mv = json!({"to":"shared","session":id,"step":"wrong","issued_generation":1});
    paired("move", mv.clone(), Some("WF-STALE-PREDECESSOR"));
    mv["step"] = "inspect".into();
    // The pending token binds the inode of the staged candidate. Compare the move on
    // this same issued candidate, not on two independently allocated staging trees.
    let issued = f.call("move", mv.clone());
    let gate = paired("move", mv.clone(), None);
    assert_eq!(issued["structuredContent"], gate);
    assert_eq!(
        paired("next", session.clone(), None)["outcome"],
        "awaiting-owner"
    );
    let (step, n) = (&gate["step_id"], &gate["issued_generation"]);
    let ack = json!({"session":id,"ack":step,"issued_generation":n,"evidence":".vibe/evidence"});
    paired("next", ack.clone(), Some("WF-APPROVAL-REQUIRED"));
    let mut decide = json!({"session":id,"step":step,"issued_generation":n,"actor":"human","confirm_digest":gate["effect_manifest_sha256"]});
    paired("decide", decide.clone(), Some("WF-APPROVAL-REQUIRED"));
    symlink(f.area.path(), f.root.join("linked")).unwrap();
    for (verb, mut a, k) in [
        (
            "start",
            json!({"track":"import","creation_key":"x"}),
            "request",
        ),
        ("next", ack.clone(), "evidence"),
        ("decide", decide.clone(), "proof"),
        ("move", mv.clone(), "destination"),
    ] {
        a[k] = "linked/sentinel".into();
        f.unsafe_call(verb, a);
    }
    fs::remove_file(f.root.join("linked")).unwrap();
    for (key, value) in [
        ("adopt_import", json!("true")),
        ("issued_generation", json!(-1)),
        ("ack", Value::Null),
        ("relay", json!(false)),
        ("session_id", json!(id)),
    ] {
        f.malformed("next", json!({"session":id,key:value}), key);
    }
    f.malformed(
        "next",
        json!({"session":id,"ack":"x","evidence":"f"}),
        "issued_generation",
    );
    f.malformed(
        "next",
        json!({"session":id,"ack":"x","adopt_import":true}),
        "adopt_import",
    );
    let sheet = gate["decision_sheet"].as_str().unwrap();
    let m: EffectManifest = serde_json::from_str(sheet.lines().last().unwrap()).unwrap();
    let revision = f.git(&["rev-parse", "HEAD"]);
    use vibe_workflow::trust::decision_bytes;
    let frame = decision_bytes(&m, &revision, Strict, Architectural, HumanConfirmed).unwrap();
    let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let key = Ed25519KeyPair::from_pkcs8(secret.as_ref()).unwrap();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let trust = f.home.path().join(".vibe/trust");
    fs::create_dir_all(&trust).unwrap();
    let pin = trust.join("workflow-signers.toml");
    let public = hex(key.public_key().as_ref());
    let anchor = format!("schema=1\n[[signers]]\nid=\"owner\"\npublic_key_hex=\"{public}\"");
    fs::write(&pin, anchor).unwrap();
    for p in [f.home.path(), trust.parent().unwrap(), &trust] {
        fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::set_permissions(&pin, fs::Permissions::from_mode(0o600)).unwrap();
    let proof = f.root.join(".vibe/proof");
    let signature = |hex: String| json!({"signer_id":"owner","signature_hex":hex}).to_string();
    decide["proof"] = ".vibe/proof".into();
    fs::write(&proof, signature("00".repeat(64))).unwrap();
    paired("decide", decide.clone(), Some("WF-APPROVAL-REQUIRED"));
    fs::write(&proof, signature(hex(key.sign(&frame).as_ref()))).unwrap();
    let mut stale = decide.clone();
    stale["confirm_digest"] = "00".repeat(32).into();
    paired("decide", stale, Some("WF-STALE-APPROVAL"));
    let tree = f.git(&["rev-parse", "HEAD^{tree}"]);
    let changed = f.git(&["commit-tree", &tree, "-m", "other"]);
    f.git(&["update-ref", "HEAD", &changed, &revision]);
    paired("decide", decide.clone(), Some("WF-STALE-APPROVAL"));
    f.git(&["update-ref", "HEAD", &revision, &changed]);
    let local = f.root.join(format!(".vibe/workflow-local/{id}"));
    let source = f.root.join(format!(".vibe/workflows/{id}"));
    let shared = f.root.join(format!("vibevm/workflows/{id}"));
    let before = snapshot(f.area.path());
    let pre = snapshot(&local);
    let locator = fs::read(local.join("locator.json")).unwrap();
    let bytes = cli("decide", &decide);
    let published = snapshot(&shared);
    // Undo only the relocation's effects, preserving the original private tree and
    // pending candidate inodes, which are part of the approval frame.
    for e in fs::read_dir(&local).unwrap().map(Result::unwrap) {
        if !pre.contains_key(Path::new(&e.file_name())) {
            if e.file_type().unwrap().is_dir() {
                fs::rename(e.path(), &source).unwrap();
            } else {
                fs::remove_file(e.path()).unwrap();
            }
        }
    }
    fs::remove_dir_all(&shared).unwrap();
    fs::write(local.join("locator.json"), locator).unwrap();
    assert_eq!(before, snapshot(f.area.path()));
    f.compare("decide", decide, &bytes, None);
    assert_eq!(published, snapshot(&shared));
    assert!(published.iter().any(|(p,v)|p.ends_with("receipt.json") && matches!(v,Entry::File(b) if serde_json::from_slice::<Value>(b).unwrap()["provenance"]=="human-confirmed")));
    paired("move", mv, None);
    fs::rename(&local, f.home.path().join("local")).unwrap();
    fs::remove_file(pin).unwrap();
    let imported = paired("next", session.clone(), None);
    assert_eq!(imported["outcome"], "awaiting-owner");
    let adopt = json!({"session":id,"adopt_import":true,"commit_digest":imported["imported_commit_sha256"],"issued_generation":imported["generation"]});
    let bytes = cli("next", &adopt);
    fs::remove_dir_all(&local).unwrap();
    f.compare("next", adopt, &bytes, None);
    let adopted = paired("next", session, None);
    assert!(adopted["import_provenance"].is_null());
    assert_eq!(adopted["outcome"], "awaiting-owner");
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
fn read_tools_match_cli_without_effects() {
    let f = Fixture::new();
    assert_eq!(
        f.paired(&["diagnose"], json!({}), None)["domains"][0]["level"],
        "unknown"
    );
    let id = f.start();
    let status = ["status", "--session", &id];
    let args = json!({"session":id});
    assert_eq!(f.paired(&status, args.clone(), None)["session_id"], id);
    let missing = vibe_workflow::state::session_id("missing").unwrap();
    f.paired(
        &["status", "--session", &missing],
        json!({"session":missing}),
        Some("WF-SESSION-NOT-FOUND"),
    );
    f.paired(&["slop"], json!({}), None);
    f.paired(
        &[
            "slop",
            "--auto-control",
            "enforce-ratchet",
            "--baseline",
            "absent.json",
            "--scope",
            ".",
        ],
        json!({"auto_control":"enforce-ratchet","baseline":"absent.json","scope":"."}),
        Some("WF-PREREQUISITE-MISSING"),
    );
    let policy = f.root.join("vibevm/workflow.toml");
    fs::create_dir_all(policy.parent().unwrap()).unwrap();
    fs::write(&policy, "schema = [\n").unwrap();
    f.paired(&status, args.clone(), Some("WF-INVALID-STATE"));
    fs::remove_file(policy).unwrap();
    f.paired(
        &["status", "--session", "../sentinel"],
        json!({"session":"../sentinel"}),
        Some("WF-UNSAFE-PATH"),
    );
    f.unsafe_call("slop", json!({"baseline":"../sentinel"}));
    f.unsafe_call("slop", json!({"scope":"../sentinel"}));
    f.unsafe_call("status", json!({"session":id,"destination":f.area.path()}));
    for key in ["path", "project_root"] {
        f.unsafe_call("diagnose", json!({key:f.area.path()}));
        f.malformed("diagnose", json!({key:"."}), key);
    }
    for key in ["session_id", "json", "relay"] {
        f.malformed("status", json!({"session":id,key:true}), key);
    }
    f.malformed("slop", json!({"baseline":null}), "baseline");
    f.malformed("slop", json!({"auto_control":"strict"}), "auto_control");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.area.path(), f.root.join("linked")).unwrap();
        f.unsafe_call("slop", json!({"scope":"linked"}));
        f.unsafe_call("slop", json!({"baseline":"linked/sentinel"}));
        f.paired(
            &["status", "--session", &id, "--destination", "linked"],
            json!({"session":id,"destination":"linked"}),
            Some("WF-UNSAFE-PATH"),
        );
    }
    let locator = f
        .root
        .join(format!(".vibe/workflow-local/{id}/locator.json"));
    let mut loc: Value = serde_json::from_slice(&fs::read(&locator).unwrap()).unwrap();
    loc["storage"] = "custom".into();
    loc["destination_id"] = json!(f.area.path());
    fs::write(locator, loc.to_string()).unwrap();
    f.paired(&status, args, Some("WF-UNSAFE-PATH"));
}

#[cfg(target_os = "linux")]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
fn verdict_input_next_parity_and_decide_requires_detached_proof() {
    use vibe_workflow::exec::{EXECUTION_TREE_FILE, ExecutionTree, NodeStatus};

    let f = Fixture::new();
    let id = f.start();
    fs::write(f.root.join(".vibe/evidence.json"), br#"{"change_id":null}"#).unwrap();
    let verdict_obj =
        json!({"verdict":"pass","summary":"ready for change","evidence":{"checks":2}});
    fs::write(f.root.join(".vibe/verdict.json"), verdict_obj.to_string()).unwrap();
    let run_paired = |verb, a: Value, err| {
        let v = argv(verb, &a);
        f.paired(&v.iter().map(String::as_str).collect::<Vec<_>>(), a, err)
    };

    // Schema & argument validation on `workflow_next` `verdict_input` (and rejected on `decide`).
    f.malformed(
        "next",
        json!({"session":id,"ack":"inspect","issued_generation":1,"evidence":".vibe/evidence.json","verdict_input":"pass"}),
        "verdict_input",
    );
    f.malformed(
        "next",
        json!({"session":id,"verdict_input":verdict_obj}),
        "verdict_input",
    );
    f.malformed(
        "decide",
        json!({"session":id,"step":"inspect","issued_generation":1,"verdict_input":verdict_obj}),
        "verdict_input",
    );
    for bad in [
        json!({"verdict":""}),
        json!({"verdict":"pass","unknown":true}),
    ] {
        run_paired(
            "next",
            json!({"session":id,"ack":"inspect","issued_generation":1,"evidence":".vibe/evidence.json","verdict_input":bad}),
            Some("WF-INVALID-STATE"),
        );
    }

    // Snapshot pre-advance session state so CLI inline, CLI @path, and MCP run from identical state.
    let wf_dir = f.root.join(format!(".vibe/workflows/{id}"));
    let local_dir = f.root.join(format!(".vibe/workflow-local/{id}"));
    let gen2_tree = wf_dir.join(format!("generations/2/{EXECUTION_TREE_FILE}"));
    let saved_commit = fs::read(wf_dir.join("commit.json")).unwrap();
    let saved_intent = fs::read(local_dir.join("intent.json")).unwrap();
    let reset_gen2 = || {
        let g2 = wf_dir.join("generations/2");
        if g2.exists() {
            fs::remove_dir_all(&g2).unwrap();
        }
        fs::write(wf_dir.join("commit.json"), &saved_commit).unwrap();
        fs::write(local_dir.join("intent.json"), &saved_intent).unwrap();
    };

    // 1. CLI inline JSON `--verdict-input`, 2. CLI `@path`, 3. MCP `workflow_next` object parity.
    let next_args = json!({"session":id,"ack":"inspect","issued_generation":1,"evidence":".vibe/evidence.json","verdict_input":verdict_obj});
    let cli_argv = argv("next", &next_args);
    let cli_bytes = f.cli(&cli_argv.iter().map(String::as_str).collect::<Vec<_>>(), 0);
    let cli_tree_bytes = fs::read(&gen2_tree).unwrap();

    reset_gen2();
    let at_bytes = f.cli(
        &[
            "next",
            "--session",
            &id,
            "--ack",
            "inspect",
            "--issued-generation",
            "1",
            "--evidence",
            ".vibe/evidence.json",
            "--verdict-input",
            "@.vibe/verdict.json",
        ],
        0,
    );
    assert_eq!(at_bytes, cli_bytes);
    assert_eq!(fs::read(&gen2_tree).unwrap(), cli_tree_bytes);

    reset_gen2();
    let mcp_report = f.compare("next", next_args, &cli_bytes, None);
    assert_eq!(mcp_report["step_id"], "create-change");
    assert_eq!(mcp_report["verdict_input"]["verdict"], "pass");
    assert_eq!(fs::read(&gen2_tree).unwrap(), cli_tree_bytes);
    let tree = ExecutionTree::from_json_bytes(&cli_tree_bytes).unwrap();
    assert_eq!(tree.journal_index, 2);
    assert_eq!(tree.node("inspect").unwrap().status, NodeStatus::Completed);
    assert_eq!(
        tree.node("inspect")
            .unwrap()
            .verdict
            .as_ref()
            .unwrap()
            .verdict,
        "pass"
    );

    // 4. `workflow decide` STILL requires a valid Ed25519 DetachedProof; `next --verdict-input` cannot bypass it.
    fs::create_dir_all(f.root.join("vibevm/workflows")).unwrap();
    let mv = json!({"to":"shared","session":id,"step":"create-change","issued_generation":2});
    let issued = f.call("move", mv.clone());
    let gate = run_paired("move", mv, None);
    assert_eq!(issued["structuredContent"], gate);
    run_paired(
        "decide",
        json!({"session":id,"step":gate["step_id"],"issued_generation":gate["issued_generation"],"actor":"human","confirm_digest":gate["effect_manifest_sha256"]}),
        Some("WF-APPROVAL-REQUIRED"),
    );
    run_paired(
        "next",
        json!({"session":id,"ack":gate["step_id"],"issued_generation":gate["issued_generation"],"evidence":".vibe/evidence.json","verdict_input":verdict_obj}),
        Some("WF-APPROVAL-REQUIRED"),
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE")]
fn workflow_diagnose_domain_cli_mcp_parity_and_escape_refusal() {
    let f = Fixture::new();
    fs::create_dir_all(f.root.join("external/openspec")).unwrap();

    let all = f.paired(&["diagnose"], json!({}), None);
    assert_eq!(all["domains"].as_array().unwrap().len(), 2);

    let root_only = f.paired(&["diagnose", "--domain", "."], json!({"domain": "."}), None);
    let root_domains = root_only["domains"].as_array().unwrap();
    assert_eq!(root_domains.len(), 1);
    assert_eq!(root_domains[0]["domain"], ".");

    let ext_only = f.paired(
        &["diagnose", "--domain", "external"],
        json!({"domain": "external"}),
        None,
    );
    let ext_domains = ext_only["domains"].as_array().unwrap();
    assert_eq!(ext_domains.len(), 1);
    assert_eq!(ext_domains[0]["domain"], "external");
    assert_eq!(ext_domains[0]["level"], "L4a");

    f.paired(
        &["diagnose", "--domain", "../escape"],
        json!({"domain": "../escape"}),
        Some("WF-UNSAFE-PATH"),
    );
    f.malformed("diagnose", json!({"domain": null}), "domain");
}
