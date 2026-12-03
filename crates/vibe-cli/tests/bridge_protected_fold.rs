//! Exercise approval and completion against a real, disposable enrolled consumer.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED");
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use vibe_workflow::state::sha256;
const FILE: &str = "vibevm/vibespecs/common/RULE.xml";
const CHANGE: &str = "vibevm/vibespecs/changes/edit-rule";
const URI: &str = "spec://org.fixture/bridge/common/RULE#Rule";
const MAN: &str = "[project]\ngroup='org.fixture'\nname='bridge'\nversion='1.0.0'\n";
const SELECTED: &str = "process='vibesdd'\n[requires.packages]\n'flow:org.vibevm.world/working-rules'='=1.0.14'\n'flow:org.vibevm.world/vibesdd'='=1.0.15'\n";
fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}
fn run(root: &Path, args: &[&str], ok: bool) -> Vec<u8> {
    let home = root.parent().unwrap().join("home");
    fs::create_dir_all(&home).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(root)
        .env(
            "RUSTUP_HOME",
            std::env::var_os("RUSTUP_HOME")
                .map(Into::into)
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join(".rustup")
                }),
        )
        .env("HOME", &home)
        .env("VIBE_SETTINGS", root.join(".vibe/test-settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{args:?}: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn wf(root: &Path, args: &[&str], ok: bool) -> Value {
    serde_json::from_slice(&run(
        root,
        &[&["--json", "workflow"][..], args].concat(),
        ok,
    ))
    .unwrap()
}
fn ack(root: &Path, v: &Value, e: Value, ok: bool) -> Value {
    let path = root.parent().unwrap().join("e.json");
    fs::write(&path, e.to_string()).unwrap();
    wf(
        root,
        &[
            "next",
            "--session",
            v["session_id"].as_str().unwrap(),
            "--ack",
            v["step_id"].as_str().unwrap(),
            "--issued-generation",
            &v["generation"].to_string(),
            "--evidence",
            path.to_str().unwrap(),
        ],
        ok,
    )
}
fn canonical(body: &str) -> String {
    vibe_specdoc::to_xml(
        &vibe_specdoc::from_xml(&format!(
            r#"<spec xmlns="https://vibevm.org/spec/1">{body}</spec>"#
        ))
        .unwrap(),
    )
}
fn start(root: &Path, key: &str) -> Value {
    wf(
        root,
        &["start", "--track", "bridge", "--creation-key", key],
        true,
    )
}
fn enroll(root: &Path, doc: &str) -> Value {
    put(root, "vibe.toml", MAN);
    put(root, FILE, doc);
    put(root, ".gitignore", ".vibe/\n");
    put(
        root,
        "vibevm/workflow.toml",
        "schema=1\ncontrol_level=\"yolo\"\n",
    );
    vibe_core::manifest::Lockfile::empty("vibe", "1970-01-01T00:00:00Z")
        .write(root.join("vibe.lock"))
        .unwrap();
    git(root, &["init", "-q"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "legacy"]);
    let demo = root.parent().unwrap().join("demo");
    fs::create_dir(&demo).unwrap();
    git(&demo, &["clone", "--quiet", root.to_str().unwrap(), "."]);
    put(&demo, "vibe.toml", format!("{MAN}{SELECTED}"));
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    let registry = registry.to_str().unwrap();
    let install = |r| {
        run(
            r,
            &[
                "--offline",
                "install",
                "--registry",
                registry,
                "--assume-yes",
            ],
            true,
        );
    };
    install(&demo);
    let mut paths = Vec::new();
    for entry in walkdir::WalkDir::new(&demo)
        .into_iter()
        .filter_entry(|e| !matches!(e.file_name().to_str(), Some(".git" | ".vibe")))
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
    {
        let name = vibe_core::machine_json_path(entry.path().strip_prefix(&demo).unwrap());
        let data = fs::read(entry.path()).unwrap();
        let before = fs::read(root.join(&name)).ok();
        if before.as_ref() != Some(&data) {
            let patch = format!(".vibe/bridge-rehearsal/{}.json", paths.len());
            let h = json!({"before":before.as_deref().map(sha256),"replacement":data});
            put(root, &patch, h.to_string());
            paths.push(name);
        }
    }
    put(
        root,
        ".vibe/bridge-rehearsal/paths.json",
        json!(paths).to_string(),
    );
    let first = start(root, "legacy");
    let inventory =
        serde_json::from_str(first["prompt"]["expected_evidence"][1].as_str().unwrap()).unwrap();
    let approved = ack(root, &first, inventory, true);
    assert_eq!(approved["step_id"], "install-enrollment");
    for f in ["vibe.toml", "vibe.lock"] {
        fs::copy(demo.join(f), root.join(f)).unwrap();
    }
    install(root);
    let lock = vibe_core::manifest::Lockfile::read(root.join("vibe.lock")).unwrap();
    let installed=["vibesdd","working-rules"].map(|name|{let row=lock.packages.iter().find(|r|r.name==name).unwrap();json!({"coordinate":format!("{}/{name}",row.group),"version":row.version,"content_hash":row.content_hash})});
    let hash = |p| sha256(&fs::read(root.join(p)).unwrap());
    ack(
        root,
        &approved,
        json!({"manifest_sha256":hash("vibe.toml"),"lock_sha256":hash("vibe.lock"),"installed":installed}),
        true,
    )
}
fn fixtures(root: &Path) {
    put(root, "outside.txt", "preserve");
    let cfg = "namespace='org.fixture/bridge'\nscan_roots=['crates/checks']\nspec_roots=['vibevm/vibespecs/common']\n";
    put(root, "specmap.toml", cfg);
    let inputs=["specmap.toml","vibe.toml","vibe.lock"].map(|path|json!({"root":root,"path":path,"sha256":sha256(&fs::read(root.join(path)).unwrap())}));
    put(root,".vibe/specmap-authority.json",json!({"schema":1,"workspace_root":root,"selected_node":".","self_coordinate":"org.fixture/bridge","self_namespace":"org.fixture/bridge","node_roots":{},"dependencies":[],"inputs":inputs}).to_string());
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
        "use proc_macro::TokenStream; #[proc_macro_attribute] pub fn verifies(_:TokenStream,item:TokenStream)->TokenStream{item}",
    );
    put(
        root,
        "crates/checks/tests/contract.rs",
        format!(
            "use marker::verifies;\n#[verifies(\"{URI}\")]\n#[test]\nfn observes() {{assert_eq!(2+2,4);}}\n"
        ),
    );
    run(
        root,
        &["change", "new", "--title", "Edit rule", "--id", "edit-rule"],
        true,
    );
    let change = root.join(CHANGE);
    let manifest = fs::read_to_string(change.join("change.toml")).unwrap();
    put(
        &change,
        "change.toml",
        format!(
            "{manifest}\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n"
        ),
    );
    put(
        &change,
        "work.toml",
        format!("schema=1\n[[items]]\nid='work-edit'\ntouches=['{FILE}']\n"),
    );
    let manifest = fs::read_to_string(change.join("change.toml")).unwrap();
    put(
        &change,
        "change.toml",
        format!(
            "{manifest}\n[[metadata.questions]]\nid='q-1'\ntext='Which rule?'\nasked_at='2026-12-02T00:00:00Z'\n[[documents]]\nrole='refinement'\npath='refinements/q-1.md'\nnormative=true\ninput=true\n"
        ),
    );
    put(&change, "refinements/q-1.md", "Rule.");
    for role in ["intent", "acceptance"] {
        put(
            &change,
            &format!("{role}.md"),
            format!("# {role}\n@fact:PROOF Recorded.\n"),
        );
    }
}
fn unchanged(root: &Path, v: &Value, bytes: &str) {
    assert_eq!(fs::read(root.join(FILE)).unwrap(), bytes.as_bytes());
    assert_eq!(
        wf(
            root,
            &["status", "--session", v["session_id"].as_str().unwrap()],
            true
        )["generation"],
        v["generation"]
    );
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
fn legacy_bridge_protects_pinned_diff() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("legacy");
    let attrs =
        r#"status="impl/done" audience="user" action="drift" actionstage="spec" ref="source""#;
    let protected = format!(
        r#"<p><Classified fact="true" {attrs} requires="implementation,verification">Classified.</Classified></p>"#
    );
    let section = format!(
        r#"<Rule title="Rule" kind="req"><p>Direct.</p>{protected}<table><tr><td>Head</td></tr><tr><td><Legacy fact="true" {attrs}>Legacy.</Legacy></td></tr></table><Child title="Child"><p>Nested.</p></Child></Rule>"#
    );
    let mut doc = canonical(&section);
    assert_eq!(enroll(&root, &doc)["step_id"], "inspect");
    fixtures(&root);
    let input = tmp.path().join("payload.xml");
    fs::write(&input, canonical(&section.replace("Direct.", "Revised."))).unwrap();
    run(
        &root,
        &[
            "change",
            "op",
            "replace",
            "--change",
            "edit-rule",
            "--target",
            URI,
            "--op-id",
            "op-edit",
            "--pin",
            "--payload-file",
            input.to_str().unwrap(),
        ],
        true,
    );
    let change = root.join(CHANGE);
    let payload = "payload/op-edit.xml";
    git(&root, &["add", "."]);
    git(&root, &["add", "-f", ".vibe/specmap-authority.json"]);
    git(&root, &["commit", "-qm", "enrolled change"]);
    let unformatted = format!("{doc}\n");
    put(&root, FILE, &unformatted);
    git(&root, &["commit", "-qam", "noncanonical baseline"]);
    let inspect = start(&root, "preflight");
    let refused = ack(&root, &inspect, json!({"change_id":"edit-rule"}), true);
    assert!(
        refused["prompt"]["body"]
            .as_str()
            .unwrap()
            .contains("fold-would-reformat"),
        "{refused}"
    );
    unchanged(&root, &refused, &unformatted);
    put(&root, FILE, &doc);
    git(&root, &["commit", "-qam", "canonical baseline"]);
    for (i, key) in ["direct", "inline"].into_iter().enumerate() {
        let proposed = if i == 0 {
            doc.replace("Direct.", "Revised.")
        } else {
            doc.replace(
                "<Legacy fact=\"true\"",
                "<Legacy requires=\"implementation,verification\" fact=\"true\"",
            )
        };
        let expected = vibe_specdoc::to_xml(&vibe_specdoc::from_xml(&proposed).unwrap());
        put(&change, payload, &expected);
        run(&root, &["change", "pin", "edit-rule", "--refresh"], true);
        let desired = expected.clone();
        for (j, bad) in [
            "requires=\"implementation,verification\"",
            "audience=\"user\"",
            "action=\"drift\"",
            "actionstage=\"spec\"",
            "ref=\"source\"",
        ]
        .iter()
        .map(|a| {
            let broken = doc.replacen(a, "", 1);
            let broken = if i == 0 {
                broken.replace("Direct.", "Revised.")
            } else {
                broken.replace("Classified.", "Revised fact.")
            };
            vibe_specdoc::from_xml(&broken)
                .map(|d| vibe_specdoc::to_xml(&d))
                .unwrap_or(broken)
        })
        .chain([
            proposed.replace("impl/done", "impl/void"),
            proposed.replace("implementation,verification", "verification,implementation"),
            proposed
                .replace("<Legacy ", "<Classified ")
                .replace("</Legacy>", "</Classified>"),
            proposed
                .replace("<Legacy ", "<Lost ")
                .replace("</Legacy>", "</Lost>"),
        ])
        .enumerate()
        {
            put(&change, payload, bad);
            let inspect = start(&root, &format!("bad-{i}-{j}"));
            let r = ack(&root, &inspect, json!({"change_id":"edit-rule"}), false);
            assert!(r["code"].is_string(), "{r}");
            unchanged(&root, &inspect, &doc);
        }
        put(&change, payload, &desired);
        run(&root, &["change", "pin", "edit-rule", "--refresh"], true);
        git(&root, &["add", "."]);
        git(
            &root,
            &["commit", "--allow-empty", "-qm", "pinned operation"],
        );
        let v = start(&root, key);
        let test = ack(&root, &v, json!({"change_id":"edit-rule"}), true);
        assert_eq!(test["step_id"], "tests", "{test}");
        let apply = ack(&root, &test, json!({"observe":true}), true);
        assert_eq!(apply["step_id"], "verify-completion", "{apply}");
        let reject = |paths: Vec<&str>| {
            let result = ack(&root, &apply, json!({"observe":true}), false);
            assert_eq!(result["code"], "WF-WRITE-AREA-VIOLATION", "{result}");
            assert_eq!(result["details"]["paths"], json!(paths));
        };
        reject(vec![FILE]);
        run(&root, &["change", "apply", "edit-rule"], true);
        assert_eq!(fs::read(root.join(FILE)).unwrap(), expected.as_bytes());
        put(&root, "outside.txt", "other");
        reject(vec!["outside.txt"]);
        fs::remove_file(root.join("outside.txt")).unwrap();
        reject(vec!["outside.txt"]);
        put(&root, "outside.txt", "preserve");
        put(&root, "new.txt", "new");
        reject(vec!["new.txt"]);
        fs::remove_file(root.join("new.txt")).unwrap();
        fs::rename(root.join("outside.txt"), root.join("new.txt")).unwrap();
        reject(vec!["new.txt", "outside.txt"]);
        fs::rename(root.join("new.txt"), root.join("outside.txt")).unwrap();
        put(&root, "outside.txt", "staged only");
        git(&root, &["add", "outside.txt"]);
        put(&root, "outside.txt", "preserve");
        reject(vec!["outside.txt"]);
        git(&root, &["add", "outside.txt"]);
        fs::rename(root.join(FILE), root.join("other.xml")).unwrap();
        reject(vec!["other.xml", FILE]);
        fs::rename(root.join("other.xml"), root.join(FILE)).unwrap();
        unchanged(&root, &apply, &expected);
        assert_eq!(
            ack(&root, &apply, json!({"observe":true}), true)["outcome"],
            "completed"
        );
        doc = expected;
        if i == 0 {
            git(&root, &["add", FILE]);
            git(&root, &["commit", "-qm", "direct fold"]);
        }
    }
    let pivot = vibe_specdoc::from_xml(&doc).unwrap();
    let md = vibe_specdoc::to_markdown(&pivot);
    let parsed = progress_core::parse::parse_document(FILE, &md);
    let fact = parsed
        .blocks
        .iter()
        .flat_map(|b| &b.facts)
        .find(|f| f.id.as_deref() == Some("Legacy"))
        .unwrap();
    let m = progress_core::terminal::fact_marker(&parsed, fact).unwrap();
    assert_eq!(
        vibe_facts::FactStatus::parse("impl/done").unwrap().state(),
        m.state
    );
    assert_eq!(
        fact.requirements.as_ref().unwrap().to_csv(),
        "implementation,verification"
    );
    assert_eq!(
        progress_core::terminal::resolve_terminal(
            "Legacy",
            m,
            fact.requirements.as_ref(),
            &progress_core::evidence::NoEvidence
        )
        .outcome,
        progress_core::terminal::TerminalOutcome::Pending
    );
}
