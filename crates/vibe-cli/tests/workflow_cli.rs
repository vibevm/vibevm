//! End-to-end workflow delivery against a real, selected Git consumer.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE");
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_workflow::{
    decision::{EffectAction, EffectManifest},
    gates::{Destination, GatePlan, Recipe, RecipeStep},
    model::{ApprovalProvenance, ControlLevel, GateClass},
    state::{session_id, sha256},
};

fn put(root: &Path, path: &str, data: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn git(root: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join(".git/no-global-config"))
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
        .unwrap()
}
fn success(o: Output) -> String {
    assert!(o.status.success(), "{o:?}");
    String::from_utf8(o.stdout).unwrap().trim().into()
}
fn snapshot(p: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(p)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(p).unwrap().to_owned(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}
struct Consumer {
    root: PathBuf,
    home: PathBuf,
}
impl Consumer {
    fn new(temp: &Path, level: &str) -> Self {
        let root = temp.join(level);
        fs::create_dir(&root).unwrap();
        let home = temp.join(format!("home-{level}"));
        fs::create_dir(&home).unwrap();
        put(
            &root,
            "vibe.toml",
            "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
        );
        put(&root, "vibevm/vibespecs/common/README.md", "# Scope\n");
        put(&root, "src/source.rs", "pub const N: usize = 1;\n");
        put(&root, ".gitignore", ".vibe/\n");
        put(&root, "vibevm/workflows/sentinel", "shared namespace\n");
        put(
            &root,
            "vibevm/workflow.toml",
            &format!(
                "schema=1\ncontrol_level='{level}'\nallow_yolo_override={}\n",
                level == "yolo"
            ),
        );
        success(git(&root, &["init", "-q"]));
        success(git(&root, &["add", "."]));
        success(git(&root, &["commit", "-qm", "consumer"]));
        assert!(!success(git(&root, &["rev-parse", "HEAD"])).is_empty());
        Self { root, home }
    }
    fn cmd(&self, args: &[&str]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
        c.current_dir(&self.root)
            .env("HOME", &self.home)
            .env("VIBE_SETTINGS", self.root.join(".vibe/settings"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.home.join("no-global-config"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env("VIBE_AGENT_RELAY", "1");
        let rustup = std::env::var_os("RUSTUP_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| dirs::home_dir().unwrap().join(".rustup"));
        c.env("RUSTUP_HOME", rustup);
        c.args(args).output().unwrap()
    }
    fn json(&self, args: &[&str], code: i32) -> Value {
        let o = self.cmd(&[&["--json", "workflow"][..], args].concat());
        assert_eq!(
            o.status.code(),
            Some(code),
            "{args:?}: {} {}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn refused(&self, args: &[&str], code: &str) {
        assert_eq!(
            self.json(args, 1),
            json!({"ok":false,"code":code,"details":null})
        );
    }
    fn start(&self, key: &str) -> Value {
        self.json(&["start", "--track", "bridge", "--creation-key", key], 0)
    }
    fn status(&self, id: &str) -> Value {
        self.json(&["status", "--session", id], 0)
    }
    fn evidence(&self, v: &Value, evidence: Value, code: i32) -> Value {
        let p = self.home.join("evidence.json");
        fs::write(&p, evidence.to_string()).unwrap();
        self.json(
            &[
                "next",
                "--session",
                s(v, "session_id"),
                "--ack",
                s(v, "step_id"),
                "--issued-generation",
                &v["generation"].to_string(),
                "--evidence",
                p.to_str().unwrap(),
            ],
            code,
        )
    }
    fn decide(&self, v: &Value, proof: bool, code: i32) -> Value {
        let n = v
            .get("issued_generation")
            .unwrap_or(&v["generation"])
            .to_string();
        let path = self.home.join("proof.json");
        let mut args = vec![
            "decide",
            "--session",
            s(v, "session_id"),
            "--step",
            s(v, "step_id"),
            "--issued-generation",
            &n,
            "--actor",
            "human",
            "--confirm-digest",
            s(v, "effect_manifest_sha256"),
        ];
        if proof {
            args.extend(["--proof", path.to_str().unwrap()]);
        }
        self.json(&args, code)
    }
    fn sign(&self, v: &Value) {
        let manifest: EffectManifest =
            serde_json::from_str(s(v, "decision_sheet").trim().lines().last().unwrap()).unwrap();
        assert_eq!(manifest.digest().unwrap(), v["effect_manifest_sha256"]);
        let bytes = vibe_workflow::trust::decision_bytes(
            &manifest,
            &success(git(&self.root, &["rev-parse", "HEAD"])),
            ControlLevel::Strict,
            GateClass::Architectural,
            ApprovalProvenance::HumanConfirmed,
        )
        .unwrap();
        // This test process is the owner, separate from every workflow process. Only the public pin and detached signature cross that boundary.
        let key = Ed25519KeyPair::from_seed_unchecked(&[23; 32]).unwrap();
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        put(
            &self.home,
            ".vibe/trust/workflow-signers.toml",
            &format!(
                "schema=1\n[[signers]]\nid='owner'\npublic_key_hex='{}'\n",
                hex(key.public_key().as_ref())
            ),
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for (p, m) in [
                ("", 0o700),
                (".vibe", 0o700),
                (".vibe/trust", 0o700),
                (".vibe/trust/workflow-signers.toml", 0o600),
            ] {
                fs::set_permissions(self.home.join(p), fs::Permissions::from_mode(m)).unwrap();
            }
        }
        put(
            &self.home,
            "proof.json",
            &json!({"signer_id":"owner","signature_hex":hex(key.sign(&bytes).as_ref())})
                .to_string(),
        );
    }
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap()
}
fn move_args(id: &str) -> [&str; 9] {
    [
        "move",
        "--session",
        id,
        "--step",
        "inspect",
        "--issued-generation",
        "1",
        "--to",
        "shared",
    ]
}
fn placement(c: &Consumer, id: &str) {
    for p in [
        format!(".vibe/workflows/{id}/commit.json"),
        format!(".vibe/workflow-local/{id}/locator.json"),
    ] {
        success(git(&c.root, &["check-ignore", "--", &p]));
    }
    for f in ["commit.json", "generations/1/workflow.toml"] {
        let p = format!("vibevm/workflows/{id}/{f}");
        assert_eq!(
            git(&c.root, &["check-ignore", "--", &p]).status.code(),
            Some(1)
        );
        assert_eq!(success(git(&c.root, &["ls-files", "--", &p])), "");
    }
    assert_eq!(
        success(git(&c.root, &["ls-files", "vibevm/workflows/sentinel"])),
        "vibevm/workflows/sentinel"
    );
}
fn imports(c: &Consumer, id: &str, temp: &Path) {
    let target = temp.join(format!("import-{id}"));
    success(git(
        &c.root,
        &["clone", "--quiet", ".", target.to_str().unwrap()],
    ));
    let rel = format!("vibevm/workflows/{id}");
    for (p, b) in snapshot(&c.root.join(&rel)) {
        let path = target.join(&rel).join(p);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b).unwrap();
    }
    let home = temp.join(format!("untrusted-{id}"));
    fs::create_dir(&home).unwrap();
    let other = Consumer { root: target, home };
    let view = other.status(id);
    assert_eq!(view["adopted"], false);
    assert_eq!(view["outcome"], "awaiting-owner");
    assert!(!other.root.join(".vibe/workflow-local").exists());
    other.json(
        &[
            "next",
            "--session",
            id,
            "--adopt-import",
            "--issued-generation",
            &view["generation"].to_string(),
            "--commit-digest",
            s(&view, "imported_commit_sha256"),
        ],
        0,
    );
    let v = other.status(id);
    assert_eq!(v["step_id"], view["step_id"]);
    assert!(v["import_provenance"].is_null());
    assert_eq!(v["outcome"], "awaiting-owner");
}
fn gate_matrix(c: &Consumer) {
    use ApprovalProvenance::*;
    use ControlLevel::*;
    use GatePlan::*;
    let p = vibe_safefs::Project::open(&c.root).unwrap();
    let mut r = Recipe {
        consumer: &p,
        staging: &p,
        evidence_root: &p,
        destination: Destination::Private,
        operation: RecipeStep::Builtin(EffectAction::Diagnose),
        session_id: session_id("matrix").unwrap(),
        step_id: "matrix".into(),
        candidates: vec![],
        fold: vec![],
        cleanup: vec![],
        tests: vec![],
        evidence: Default::default(),
    };
    for (a, guard) in [
        (EffectAction::Diagnose, Automatic(AutoRoutine)),
        (EffectAction::ProductFreeze, AwaitingOwner),
    ] {
        r.operation = RecipeStep::Builtin(a);
        let e = r.observe().unwrap();
        assert_eq!(e.plan(Strict), AwaitingOwner);
        assert_eq!(e.plan(YoloArchGuard), guard);
        assert_eq!(e.plan(Yolo), Automatic(AutoYolo));
    }
    r.operation = RecipeStep::Builtin(EffectAction::Promote);
    assert_eq!(r.observe().err().unwrap().as_str(), "WF-MISSING-SELECTION");
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
fn workflow_cli_contract() {
    let temp = tempfile::tempdir().unwrap();
    let c = Consumer::new(temp.path(), "strict");
    let empty = temp.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let diagnose = ["diagnose", "--path", empty.to_str().unwrap()];
    assert_eq!(c.json(&diagnose, 0)["domains"][0]["level"], "unknown");
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
    let summary = success(c.cmd(&["workflow", "diagnose"]));
    let report = c.json(&["diagnose"], 0);
    let binding = report["project_binding"].as_str().unwrap();
    assert_eq!(binding.len(), 64);
    assert!(!summary.contains(binding));
    let domains = report["domains"].as_array().unwrap();
    assert!(summary.contains(&format!("Domains: {}", domains.len())));
    assert!(summary.contains("Next: vibe workflow list"));
    let name = domains[0]["domain"].as_str().unwrap();
    let level = domains[0]["level"].as_str().unwrap();
    assert!(summary.contains(&format!("{name}: coverage {level}")));
    let help = success(c.cmd(&["--help"]));
    let (_, authoring) = help.split_once("Project & Spec Authoring").unwrap();
    assert!(
        authoring
            .lines()
            .skip(1)
            .take_while(|l| !l.is_empty())
            .any(|l| l.trim_start().starts_with("workflow ")),
        "{help}"
    );
    let help = success(c.cmd(&["workflow", "--help"]));
    for v in [
        "start", "status", "next", "decide", "move", "diagnose", "slop",
    ] {
        assert!(
            help.lines().any(|l| l.split_whitespace().next() == Some(v)),
            "{help}"
        );
    }
    let id = session_id("pilot").unwrap();
    placement(&c, &id);
    gate_matrix(&c);
    c.refused(
        &["start", "--track", "upgrade", "--creation-key", "u"],
        "WF-PREREQUISITE-MISSING",
    );
    c.refused(
        &["start", "--track", "import", "--creation-key", "pilot"],
        "WF-MISSING-SELECTION",
    );
    c.refused(
        &["start", "--track", "adopt", "--creation-key", "pilot"],
        "WF-MISSING-SELECTION",
    );
    let before = snapshot(&c.root);
    assert_eq!(
        c.json(&["slop", "--scope", "."], 0)["auto_control"],
        "advisory"
    );
    assert_eq!(snapshot(&c.root), before);
    for flag in ["--control", "--control-level"] {
        c.refused(
            &[
                "start",
                "--track",
                "bridge",
                "--creation-key",
                "pilot",
                flag,
                "yolo",
            ],
            "WF-INVALID-STATE",
        );
    }
    c.refused(
        &[
            "start",
            "--track",
            "bridge",
            "--creation-key",
            "pilot",
            "--storage",
            "custom",
        ],
        "WF-UNSAFE-PATH",
    );
    c.refused(&["status", "--session", &id], "WF-SESSION-NOT-FOUND");
    assert!(!c.root.join(".vibe/workflows").exists());
    let start = c.start("pilot");
    assert_eq!(start, c.start("pilot"));
    assert_eq!(start["session_id"], id);
    let local = c.root.join(format!(".vibe/workflows/{id}"));
    let before = snapshot(&local);
    let v = c.json(&["next", "--session", &id, "--relay"], 0);
    assert_eq!(v["prompt"], start["prompt"]);
    for pending in [true, false] {
        let v: Value = serde_json::from_str(&success(c.cmd(&["--json", "command"]))).unwrap();
        assert_eq!(v["pending"], pending);
        if pending {
            assert!(s(&v, "intent").contains("workflow next"));
        }
    }
    assert_eq!(snapshot(&local), before);
    put(&c.root, "docs/outside.md", "keep");
    let refused = c.evidence(&start, json!({"change_id":null}), 1);
    assert_eq!(
        refused,
        json!({"ok":false,"code":"WF-WRITE-AREA-VIOLATION","details":{"paths":["docs/outside.md"]}})
    );
    assert_eq!(fs::read(c.root.join("docs/outside.md")).unwrap(), b"keep");
    assert_eq!(snapshot(&local), before);
    assert_eq!(c.status(&id)["generation"], start["generation"]);
    fs::remove_file(c.root.join("docs/outside.md")).unwrap();
    let relocate = move_args(&id);
    let paused = c.json(&relocate, 0);
    assert_eq!(paused["outcome"], "awaiting-owner");
    let view = c.status(&id);
    assert_eq!(view, c.json(&["next", "--session", &id], 0));
    assert_eq!(view["digests"], json!([paused["effect_manifest_sha256"]]));
    assert_eq!(c.decide(&view, false, 1)["code"], "WF-APPROVAL-REQUIRED");
    assert_eq!(
        c.evidence(&view, json!({}), 1)["code"],
        "WF-APPROVAL-REQUIRED"
    );
    c.sign(&view);
    let valid = fs::read(c.home.join("proof.json")).unwrap();
    put(
        &c.home,
        "proof.json",
        &json!({"signer_id":"owner","signature_hex":"00".repeat(64)}).to_string(),
    );
    assert_eq!(c.decide(&view, true, 1)["code"], "WF-APPROVAL-REQUIRED");
    assert_eq!(view, c.status(&id));
    fs::write(c.home.join("proof.json"), valid).unwrap();
    let moved = c.decide(&view, true, 0);
    let shared = c.root.join(format!("vibevm/workflows/{id}"));
    let committed = snapshot(&shared);
    assert_eq!(moved, c.json(&relocate, 0));
    assert_eq!(committed, snapshot(&shared));
    assert_eq!(
        c.json(&["next", "--session", &id], 0)["prompt"],
        start["prompt"]
    );
    imports(&c, &id, temp.path());
    let y = Consumer::new(temp.path(), "yolo");
    let start = y.start("different");
    let id = s(&start, "session_id");
    placement(&y, id);
    let args = move_args(id);
    let moved = y.json(&args, 0);
    let bytes = snapshot(&y.root.join(format!("vibevm/workflows/{id}")));
    assert!(bytes.iter().any(|(p, b)| p.ends_with("receipt.json")
        && serde_json::from_slice::<Value>(b).unwrap()["provenance"] == "auto-yolo"));
    assert_eq!(moved, y.json(&args, 0));
    assert_eq!(
        bytes,
        snapshot(&y.root.join(format!("vibevm/workflows/{id}")))
    );
    imports(&y, id, temp.path());
    let separate = tempfile::tempdir().unwrap();
    strict_contract(&Consumer::new(separate.path(), "strict"));
}

use vibe_requirements::change::review::review_change;
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::Workspace;
const URI: &str = "spec://org.fixture/alpha/common/SESSION#Rule";
const DAY: &str = "2026-12-03";
const FILE: &str = "crates/checks/tests/contract.rs";
const PROCESS: &str = "schema=1\nname='desk'\n[[artifact]]\nid='intent'\nrole='intent'\n[[artifact]]\nid='record'\npatterns=['review.md']\nneeds=['intent']\n[[gate]]\nid='presence'\nkind='review-recorded'\npattern='review.md'\n";
fn contract_files(root: &Path) {
    let project = "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\nprocess='desk'\n";
    let config = "namespace='org.fixture/alpha'\nscan_roots=['crates/checks']\nspec_roots=['vibevm/vibespecs']\n";
    put(root, "vibe.toml", project);
    put(root, "specmap.toml", config);
    let inputs = [
        ("specmap.toml", Some(sha256(config.as_bytes()))),
        ("vibe.toml", Some(sha256(project.as_bytes()))),
        ("vibe.lock", None),
    ]
    .map(|(path, sha256)| serde_json::json!({"root":root,"path":path,"sha256":sha256}));
    put(root,".vibe/specmap-authority.json", &serde_json::json!({"schema":1,"workspace_root":root,"selected_node":".","self_coordinate":"org.fixture/alpha","self_namespace":"org.fixture/alpha","node_roots":{},"dependencies":[],"inputs":inputs}).to_string());
    put(root, "vibevm/vibespecs/processes/desk.toml", PROCESS);
    let doc = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <Rule title=\"Rule\" kind=\"req\">\n    <p>Original.</p>\n  </Rule>\n</spec>\n";
    put(root, "vibevm/vibespecs/common/SESSION.xml", doc);
    put(
        root,
        "Cargo.toml",
        "[workspace]\nmembers=['crates/checks','marker']\nresolver='2'\n",
    );
    put(
        root,
        "crates/checks/Cargo.toml",
        "[package]\nname='checks'\nversion='0.1.0'\nedition='2021'\n[dev-dependencies]\nmarker={path='../../marker'}\n",
    );
    put(
        root,
        "marker/Cargo.toml",
        "[package]\nname='marker'\nversion='0.1.0'\nedition='2021'\n[lib]\nproc-macro=true\n",
    );
    put(
        root,
        "marker/src/lib.rs",
        "use proc_macro::TokenStream; #[proc_macro_attribute] pub fn verifies(_: TokenStream, item: TokenStream) -> TokenStream {item}",
    );
    put(
        root,
        FILE,
        &format!(
            "use marker::verifies;\n#[verifies(\"{URI}\")]\n#[test]\nfn establishes_rule() {{ assert_eq!(2 + 2, 4); }}\n"
        ),
    );
}
fn create(root: &Path, change: &Path, id: &str) {
    put(
        change,
        "change.toml",
        &format!(
            "schema=1\n[change]\nid='{id}'\nselected_node='.'\nslug='change-rule'\ntitle='Change rule'\n[[documents]]\nrole='intent'\npath='intent.md'\nnormative=true\ninput=true\n[[documents]]\nrole='acceptance'\npath='acceptance.md'\nnormative=true\ninput=true\n"
        ),
    );
    put(change, "intent.md", "# Intent\n@fact:INTENT Change rule.\n");
    put(
        change,
        "acceptance.md",
        "# Acceptance\n@fact:ACCEPT Verify rule.\n",
    );
    put(change, "review.md", "Recorded, not approved.\n");
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='retext'\ntarget='{URI}'\npayload='payload/op-1.xml'\n"
    );
    put(change, "delta.toml", &delta);
    put(
        change,
        "payload/op-1.xml",
        &fs::read_to_string(root.join("vibevm/vibespecs/common/SESSION.xml"))
            .unwrap()
            .replace("Original.", "Revised."),
    );
    let selected = Workspace::discover_selected(root).unwrap();
    let review = review_change(&selected, id, None, false, DAY, &HostTraceCoverage).unwrap();
    put(
        change,
        "delta.toml",
        &format!(
            "{delta}base='{}'\n",
            review.operations[0].current_digest.as_deref().unwrap()
        ),
    );
}

fn strict_contract(c: &Consumer) {
    let root = &c.root;
    contract_files(root);
    let id = "chg-00000000000000000000000000000001";
    let change = root.join("vibevm/vibespecs/changes").join(id);
    create(root, &change, id);
    success(git(root, &["add", "."]));
    success(git(root, &["add", "-f", ".vibe/specmap-authority.json"]));
    success(git(root, &["commit", "-qm", "selected contract and test"]));
    let start = c.start("contract");
    let v = c.evidence(&start, json!({"change_id":id}), 0);
    assert_eq!(v["step_id"], "tests");
    let pause = c.evidence(&v, json!({"observe":true}), 0);
    assert_eq!(pause["outcome"], "awaiting-owner", "{pause}");
    c.sign(&pause);
    let approved = c.decide(&pause, true, 0);
    let head = success(git(root, &["rev-parse", "HEAD"]));
    let p = root.join(FILE);
    fs::write(
        &p,
        fs::read_to_string(&p).unwrap().replace("2 + 2", "2 + 3"),
    )
    .unwrap();
    let refusal = c.evidence(&approved, json!({"observe":true}), 1);
    assert_eq!(refusal["code"], "WF-STALE-APPROVAL");
    assert!(refusal.get("prompt").is_none());
    assert_eq!(
        c.status(s(&start, "session_id"))["generation"],
        approved["generation"]
    );
    assert_eq!(head, success(git(root, &["rev-parse", "HEAD"])));
}
