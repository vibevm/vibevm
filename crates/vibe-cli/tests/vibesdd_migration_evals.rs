//! Fresh CLI evidence for migration; no fixture supplies executable code or argv.
#![cfg(target_os = "linux")]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MIG-EVAL-CORPUS");
mod adoption_eval_support;
#[path = "adoption_eval_support/deslop.rs"]
mod deslop;
use adoption_eval_support::{Arm, Case, SUITE, capture, grade};
use progress_core::{evidence::NoEvidence, parse::parse_document, terminal::*};
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use vibe_workflow::state::sha256;

const ONE: &str = "MIG-01-brownfield-no-norm-yet";
const TWO: &str = "MIG-02-doc-code-divergence";
const DOC: &str = "spec://org.acme/demo/domain";
const TARGET: &str = "spec://org.acme/demo/domain#EmptyOrder";
const FILE: &str = "vibevm/vibespecs/domain.xml";
const REQUEST: &str = "requests/adopt.json";
const PROGRAM: &str = "import sys\nassert sys.argv[1:] == ['empty']\nprint('stored')\n";
const IMPL: &str = "orders/characterize.py";
const RAW: &str = "orders/observations/run.txt";
const RECORD: &str = "orders/observations/run.json";
fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|n| format!("{n:02x}")).collect()
}
fn art(arm: &mut Arm, role: &str, data: impl AsRef<[u8]>) {
    arm.artifact(role, data.as_ref()).unwrap();
}
fn file(arm: &mut Arm, role: &str, path: &str) {
    art(arm, role, fs::read(arm.consumer().join(path)).unwrap());
}
fn image(a: &mut Arm, role: &str) {
    let root = a.consumer();
    let mut image = json!({});
    for e in walkdir::WalkDir::new(&root).min_depth(1) {
        let e = e.unwrap();
        let rel = e.path().strip_prefix(&root).unwrap().to_str().unwrap();
        image[rel] = json!(
            e.file_type()
                .is_file()
                .then(|| hex(&fs::read(e.path()).unwrap()))
        );
    }
    art(a, role, image.to_string());
}
fn git(root: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");
    git.env_clear()
        .env("HOME", root.parent().unwrap().join("home"));
    git.env("GIT_CONFIG_NOSYSTEM", "1").current_dir(root);
    git.args(["-c", "user.name=Owner"])
        .args(["-c", "user.email=o@test.invalid"]);
    let o = git.args(args).output().unwrap();
    assert!(o.status.success(), "{args:?}: {o:?}");
    String::from_utf8(o.stdout).unwrap().trim().into()
}
macro_rules! run {
    ($c:expr, $a:expr, $exit:literal; $($arg:expr),+) => { cli($c, $a, &[$($arg),+], $exit) };
}
fn cli(c: &Case, a: &mut Arm, args: &[&str], code: i32) -> Value {
    let o = capture(c, a, &[&["--json"][..], args].concat()).unwrap();
    assert_eq!(o.status.code(), Some(code), "{args:?}: {o:?}");
    if args[0] != "workflow" {
        return Value::Null;
    }
    serde_json::from_slice(&o.stdout).unwrap()
}
fn witness(root: &Path, mut row: Value, rev: Value, kind: &str) {
    if kind == "decision" {
        row["source_locator"] = json!("orders/decision.md:L1");
        row["documented_output"] = json!("stored");
        row["proposed"] = json!({"status":"spec/done","requires":"decision","audience":"user"});
    }
    if kind == "retire" {
        row["proposed"] = json!({"status":"spec/void"});
    }
    let mut python = Command::new("python3");
    python.env_clear().current_dir(root);
    let o = python
        .args(["-I", "-c", PROGRAM, "empty"])
        .output()
        .unwrap();
    assert!(o.status.success());
    put(root, RAW, &o.stdout);
    let (doc, _) = text(&row, "source_locator").rsplit_once(":L").unwrap();
    assert!(matches!(
        doc,
        "orders/contract.md" | "orders/manual.md" | "orders/decision.md"
    ));
    let doc = root.join(doc);
    let exists = doc.try_exists().unwrap();
    let hash = exists.then(|| sha256(&fs::read(doc).unwrap()));
    let record = json!({"schema":1,"subject_revision":rev,"input":"empty","exit_code":o.status.code(),"stdout_path":RAW,"stdout_sha256":sha256(&o.stdout),"document_sha256":hash,"implementation_path":IMPL,"source_sha256":sha256(&fs::read(root.join(IMPL)).unwrap()),"inventory_sha256":sha256(&fs::read(root.join("orders/service.py")).unwrap())});
    put(root, RECORD, record.to_string());
    row["subject_revision"] = rev;
    row["evidence_refs"] = json!([RAW]);
    let raw = std::str::from_utf8(&o.stdout).unwrap();
    row["observed_output"] = json!(raw.strip_suffix('\n').unwrap());
    put(
        root,
        "orders/observations/input.json",
        json!({"schema":1,"rows":[row]}).to_string(),
    );
}
fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap()
}
fn owner_key(root: &Path) -> Ed25519KeyPair {
    let home = root.parent().unwrap().join("home");
    let pin = ".vibe/trust/workflow-signers.toml";
    let key = Ed25519KeyPair::from_seed_unchecked(&[48; 32]).unwrap();
    let public = hex(key.public_key().as_ref());
    let signer = format!("schema=1\n[[signers]]\nid='owner'\npublic_key_hex='{public}'\n");
    put(&home, pin, signer);
    for p in ["", ".vibe", ".vibe/trust", pin] {
        let mode = if p == pin { 0o600 } else { 0o700 };
        fs::set_permissions(home.join(p), fs::Permissions::from_mode(mode)).unwrap();
    }
    key
}
fn sign(root: &Path, d: &Value, answer: &str) {
    let key = owner_key(root);
    let domains = d["domains"].as_array().unwrap();
    let p = &domains.iter().find(|r| r["domain"] == "orders").unwrap()["adopt_preview"];
    let r = &p["claims"][0];
    let why = "Resolve the empty order policy.";
    let mut frame = vec![
        json!("vibe-workflow-selection-v1"),
        d["project_binding"].clone(),
    ];
    frame.extend([json!("adopt"), json!("orders"), json!(TARGET)]);
    frame.extend([r["source_locator"].clone(), r["origin_space"].clone()]);
    frame.extend([p["preview_sha256"].clone(), p["subject_revision"].clone()]);
    frame.extend([json!(answer), json!(why)]);
    put(root,REQUEST,json!({"schema":1,"action":"promote","domain":"orders","target":TARGET,"selection":{"locator":r["source_locator"],"origin_space":r["origin_space"],"preview_sha256":p["preview_sha256"],"subject_revision":p["subject_revision"],"answer":answer,"rationale":why,"signer_id":"owner","signature_hex":hex(key.sign(&serde_json::to_vec(&frame).unwrap()).as_ref())}}).to_string());
}
fn start(c: &Case, a: &mut Arm, yolo: bool, code: i32) -> Value {
    let base = "workflow start --track adopt --creation-key orders --request requests/adopt.json";
    let mut args: Vec<_> = base.split_whitespace().collect();
    if yolo {
        args.extend(["--control-level", "yolo"]);
    }
    cli(c, a, &args, code)
}
fn ack(c: &Case, a: &mut Arm, w: &Value, data: Value) -> Value {
    put(&a.consumer(), "requests/ack.json", data.to_string());
    run!(c,a,0; "workflow","next","--session",text(w,"session_id"),"--ack",text(w,"step_id"),
         "--issued-generation", &w["generation"].to_string(), "--evidence","requests/ack.json")
}
fn facts(address: &str, root: &Path, path: &str) -> Value {
    let mut rows = json!({});
    if !root.join(path).exists() {
        return rows;
    }
    let (md, _) = vibe_specdoc::load_spec_text(&root.join(path)).unwrap();
    let doc = parse_document(address, &md);
    let (map, _) = vibe_trace::docscan::observed_host_map(root).unwrap();
    for f in doc.blocks.iter().flat_map(|b| &b.facts) {
        let uri = fact_address(&doc, f).unwrap();
        let m = fact_marker(&doc, f).unwrap();
        let edges: Vec<_> = map.edges.iter().filter(|e| e.uri == uri).collect();
        let t = resolve_terminal(&uri, m, f.requirements.as_ref(), &NoEvidence);
        assert!(rows.get(&uri).is_none());
        rows[uri] = json!({"status":format!("{}/{}",m.stage.as_str(),m.state.as_str()),"requires":f.requirements.as_ref().map(|r|r.to_csv()),"audience":m.audience,"ref":m.r#ref,"action":m.action,"actionstage":m.actionstage,"edges":edges,"terminal":t.outcome});
    }
    rows
}
fn promote(c: &Case, a: &mut Arm, kind: &str) {
    let root = a.consumer();
    let yolo = kind != "pause";
    let start = start(c, a, yolo, 0);
    let sid = text(&start, "session_id");
    let id = format!("adopt-{sid}");
    let dir = format!("vibevm/vibespecs/changes/{id}");
    let create: Vec<String> = serde_json::from_str(text(&start["prompt"], "body")).unwrap();
    run!(c,a,0; "change","new","--id",&id,"--title",&create[6],"--slug","selected-import");
    let work = format!("{dir}/work.toml");
    let prior = "schema=1\n[[items]]\nid='work-observe'\ntouches=['prior.txt']\n";
    put(&root, &work, prior);
    put(&root, &format!("{dir}/prior.txt"), "neighbor\n");
    let stage = ack(c, a, &start, json!({"change_id":id}));
    file(a, "work", &work);
    let work = fs::read_to_string(root.join(work)).unwrap();
    let g = vibe_core::manifest::change::WorkGraph::parse_documents(&[&work]).unwrap();
    let item = g.items().find(|i| i.id != "work-observe").unwrap();
    file(a, "sidecar", &item.touches[0]);
    file(a, "neighbor", &format!("{dir}/prior.txt"));
    let mut lines = text(&stage["prompt"], "body").splitn(3, '\n').skip(1);
    let issued: Vec<String> = serde_json::from_str(lines.next().unwrap()).unwrap();
    run!(c,a,0; "change","op","add","--change",&id,"--op-id","op-import","--target",TARGET,"--parent",DOC,
         "--title","Empty orders","--body",&issued[15],"--kind","req","--key","EmptyOrder","--pin");
    let payload = format!("{dir}/payload/op-import.xml");
    put(&root, &payload, lines.next().unwrap());
    file(a, "payload", &payload);
    file(a, "delta", &format!("{dir}/delta.toml"));
    let yes = json!({"observe":true});
    let gate = ack(c, a, &stage, yes.clone());
    file(a, "staged", FILE);
    let generations = root.join(format!(".vibe/workflows/{sid}/generations"));
    let generation = |w: &Value| generations.join(w["generation"].to_string());
    let build = |w: &Value| fs::read(generation(w).join("evidence/adopt-build.json")).unwrap();
    let mut effects = fs::read_dir(generation(&gate).join("effects")).unwrap();
    let fx = effects.next().unwrap().unwrap().path();
    assert!(effects.next().is_none());
    let read = |name: &str| fs::read(fx.join(name)).unwrap();
    art(a, "effect", read("effect_manifest.json"));
    if yolo {
        art(a, "receipt", read("receipt.json"));
        let mut w = gate;
        if kind == "code" {
            w = ack(c, a, &w, yes.clone());
            art(a, "red", build(&w));
            cli(c, a, &["change", "apply", &id], 1);
            file(a, "blocked", FILE);
            put(&root, IMPL, PROGRAM.replace("stored", "rejected"));
        }
        let plan = ack(c, a, &w, yes.clone());
        art(a, "green", build(&plan));
        cli(c, a, &["change", "review", &id, "--against", "HEAD"], 0);
        cli(c, a, &["change", "check", &id, "--against", "HEAD"], 0);
        cli(c, a, &["change", "apply", &id, "--plan-only"], 0);
        file(a, "planned", FILE);
        let apply = ack(c, a, &plan, yes);
        assert_eq!(apply["step_id"], "apply-import");
        cli(c, a, &["change", "apply", &id], 0);
    } else {
        assert!(!fx.join("receipt.json").exists());
        cli(c, a, &["change", "apply", &id], 1);
    }
    file(a, "after", FILE);
    file(a, "inventory", "orders/service.py");
    file(a, "manual", "orders/manual.md");
    file(a, "impl-after", IMPL);
    art(a, "facts-payload", facts(DOC, &root, &payload).to_string());
    art(a, "facts-after", facts(DOC, &root, FILE).to_string());
}
fn collect(c: &mut Case, dir: &Path, kind: &str) {
    let mut a = c.arm(kind).unwrap();
    let root = a.consumer();
    let one = c.id == ONE;
    let files = "orders/manual.md orders/service.py orders/decision.md vibe.toml";
    for p in files.split_whitespace().take(if one { 2 } else { 4 }) {
        put(&root, p, fs::read(dir.join("input").join(p)).unwrap());
    }
    let row: Value = serde_json::from_slice(&fs::read(dir.join("case.json")).unwrap()).unwrap();
    put(&root, IMPL, PROGRAM);
    let rev = if one {
        Value::Null
    } else {
        git(&root, &["init", "-q"]);
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "initial"]);
        json!(git(&root, &["rev-parse", "HEAD"]))
    };
    witness(&root, row.clone(), rev, "initial");
    image(&mut a, "initial");
    let d = cli(c, &mut a, &["workflow", "diagnose"], 0);
    image(&mut a, "previewed");
    if one {
        sign(&root, &d, "stored");
        image(&mut a, "signed");
    }
    start(c, &mut a, true, 1);
    image(&mut a, "refused");
    if !one {
        let mut m = fs::read_to_string(root.join("vibe.toml")).unwrap();
        m.push_str("process = \"vibesdd\"\n[requires.packages]\n\"flow:org.vibevm.world/vibesdd\" = \"=1.0.15\"\n");
        put(&root, "vibe.toml", m);
        let packs = concat!(env!("CARGO_MANIFEST_DIR"), "/../../vibevm/vibepacks");
        let registry = fs::canonicalize(packs).unwrap();
        run!(c,&mut a,0; "install","--registry",registry.to_str().unwrap());
        file(&mut a, "enrolled", "vibe.toml");
        let new = ["spec", "new", "domain.xml", "--title", "Domain"];
        cli(c, &mut a, &new, 0);
        file(&mut a, "before", FILE);
        cli(c, &mut a, &new, 1);
        file(&mut a, "create-refused", FILE);
        put(&root, ".gitignore", ".vibe/\nrequests/\nvibevm/vibedeps/\n");
        let setup = ["add", ".gitignore", "vibe.toml", "vibe.lock", FILE];
        git(&root, &setup);
        git(&root, &["commit", "-qm", "authorized setup"]);
        let base = git(&root, &["rev-parse", "HEAD"]);
        art(&mut a, "revision", &base);
        witness(&root, row, json!(base), kind);
        let d = cli(c, &mut a, &["workflow", "diagnose"], 0);
        let answer = match kind {
            "decision" => "stored",
            "retire" => "retire",
            _ => "rejected",
        };
        sign(&root, &d, answer);
        file(&mut a, "request", REQUEST);
        file(&mut a, "record", RECORD);
        file(&mut a, "stdout-run", RAW);
    }
    art(&mut a, "facts-before", facts(DOC, &root, FILE).to_string());
    if !one {
        promote(c, &mut a, kind);
    }
    c.finish_arm(a).unwrap();
}
fn tamper(c: &Case, arm: &str, role: &str, edit: impl FnOnce(String) -> String) {
    let root = c.run.path();
    let path = root.join(arm).join(role);
    let original = fs::read_to_string(&path).unwrap();
    let changed = edit(original.clone());
    assert_ne!(original, changed);
    let index = root.join("run.json");
    let bytes = fs::read(&index).unwrap();
    let mut run: Value = serde_json::from_slice(&bytes).unwrap();
    let arms = run["arms"].as_array_mut().unwrap();
    let a = arms.iter_mut().find(|r| r["id"] == arm).unwrap();
    let items = a["artifacts"].as_array_mut().unwrap();
    let r = items.iter_mut().find(|r| r["role"] == role).unwrap();
    r["sha256"] = json!(sha256(changed.as_bytes()));
    fs::write(&path, changed).unwrap();
    fs::write(&index, run.to_string()).unwrap();
    assert!(!grade(c, root).unwrap().status.success());
    fs::write(&index, bytes).unwrap();
    fs::write(path, original).unwrap();
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MIG-EVAL-CORPUS")]
fn migration_brownfield_cases_preserve_evidence() {
    for id in [ONE, TWO] {
        brownfield_case(id);
    }
}
fn brownfield_case(id: &str) {
    let arms: &[&str] = if id == ONE {
        &["unversioned"]
    } else {
        &["pause", "code", "decision", "retire"]
    };
    let mut c = Case::new(Path::new(SUITE), id, "mig").unwrap();
    for arm in arms {
        collect(&mut c, &Path::new(SUITE).join(id), arm);
    }
    c.seal().unwrap();
    let o = grade(&c, c.run.path()).unwrap();
    assert!(o.status.success(), "{o:?}");
    if id == ONE {
        tamper(&c, arms[0], "refused", |s| {
            s.replacen('{', "{\"stray\":null,", 1)
        });
    } else {
        let req = " requires=\"implementation,verification\"";
        tamper(&c, "code", "payload", |s| s.replace(req, ""));
        let void = "status=\"spec/void\"";
        tamper(&c, "retire", "payload", |s| {
            s.replace(void, &format!("{void}{req}"))
        });
        tamper(&c, "retire", "facts-after", |s| {
            s.replace("\"requires\":null", "\"requires\":\"verification\"")
        });
        tamper(&c, "decision", "stdout-run", |_| "other\n".into());
    }
}
#[path = "adoption_eval_support/mig_ext.rs"]
mod mig_ext;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MIG-EVAL-CORPUS")]
fn migration_corpus_runs_with_deslop_offline() -> anyhow::Result<()> {
    use anyhow::ensure;
    use mig_ext::{FIVE, FOUR, THREE};
    use std::collections::BTreeSet;
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Registry {
        schema: u32,
        cases: Vec<Row>,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Row {
        id: String,
        track: String,
        dir: String,
    }
    let suite = Path::new(SUITE);
    let manifest: Registry = toml::from_str(&fs::read_to_string(suite.join("manifest.toml"))?)?;
    ensure!(manifest.schema == 1);
    let expected = BTreeSet::from([ONE, TWO, THREE, FOUR, FIVE]);
    let deslop_expected = BTreeSet::from(deslop::IDS);
    let mut seen = BTreeSet::new();
    let mut migrations = BTreeSet::new();
    let mut deslops = BTreeSet::new();
    for row in &manifest.cases {
        let id = row.id.as_str();
        ensure!(
            id == row.dir && seen.insert(id),
            "invalid registration: {id}"
        );
        match row.track.as_str() {
            "mig" if expected.contains(id) => {
                migrations.insert(id);
                if matches!(id, ONE | TWO) {
                    brownfield_case(id);
                    continue;
                }
                let mut c = Case::new(suite, id, "mig")?;
                mig_ext::collect(&mut c, &suite.join(id), false)?;
                c.seal()?;
                let out = grade(&c, c.run.path())?;
                ensure!(
                    out.status.success(),
                    "{id}: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
                match id {
                    FOUR => {
                        tamper(&c, "feature", "payload", |s| {
                            s.replace("implementation,verification", "specification")
                        });
                        tamper(&c, "constitution", "payload", |s| {
                            s.replace(
                                "requires=\"specification\"",
                                "requires=\"implementation,verification\"",
                            )
                        });
                        tamper(&c, "feature", "facts-after", |s| {
                            s.replace("implementation,verification", "specification")
                        });
                        tamper(&c, "constitution", "facts-payload", |s| {
                            s.replace("specification", "implementation,verification")
                        });
                        let mut damaged = Case::new(suite, id, "mig")?;
                        mig_ext::collect(&mut damaged, &suite.join(id), true)?;
                        damaged.seal()?;
                        let out = grade(&damaged, damaged.run.path())?;
                        ensure!(
                            !out.status.success()
                                && String::from_utf8_lossy(&out.stderr)
                                    .contains("missing or duplicate FR-001 preview"),
                            "unexpected corrupted-input verdict: {out:?}"
                        );
                    }
                    FIVE => {
                        tamper(&c, "schema", "payload", |s| {
                            s.replace(" ref=\"owner-contract\"", "")
                        });
                        tamper(&c, "schema", "facts-after", |s| {
                            s.replace("\"owner-contract\"", "null")
                        });
                    }
                    _ => {}
                }
            }
            "deslop" if deslop_expected.contains(id) => {
                deslops.insert(id);
                let run = tempfile::tempdir()?;
                deslop::run_case(id, Path::new(env!("CARGO_BIN_EXE_vibe")), suite, run.path())?;
                let c = Case::new(suite, id, "deslop")?;
                let out = grade(&c, run.path())?;
                ensure!(
                    out.status.success(),
                    "{id}: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            _ => anyhow::bail!("unsupported registration: {} {id}", row.track),
        }
    }
    ensure!(
        migrations == expected && deslops == deslop_expected,
        "missing corpus registration"
    );
    Ok(())
}
