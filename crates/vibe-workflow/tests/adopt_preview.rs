specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY");
use serde_json::{Value, json};
use specmark::spec;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_workspace::vibedeps::sha256_bytes as hash;
const RAW: &str = "orders/observations/run.txt";
const RUN: &str = "orders/observations/run.json";
const SIDE: &str = "orders/observations/sidecar.json";
const ABS: &str = "orders/observations/absence.json";
const INDEX: &str = "orders/observations/input.json";
const DOC: &str = "orders/manual.md";
fn snapshot(p: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(p).unwrap() {
        let f = entry.unwrap().path();
        let bytes = if f.is_dir() {
            all.extend(snapshot(&f));
            None
        } else {
            Some(fs::read(&f).unwrap())
        };
        all.insert(f, bytes);
    }
    all
}
fn preview(root: &Path) -> Value {
    let before = snapshot(root);
    let rows = vibe_workflow::diagnose::diagnose(root).unwrap().domains;
    assert_eq!(before, snapshot(root));
    let row = rows.into_iter().find(|r| r.domain == "orders").unwrap();
    json!(row.adopt_preview.unwrap())
}
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY")]
fn adopt_preview_retains_witnesses_without_native_state() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("orders/observations")).unwrap();
    let python = r#"import sys; print("stored" if sys.argv[1] == "empty" else "rejected")"#;
    let args = ["-I", "-c", python, "empty"];
    let run = Command::new("python3").args(args).output().unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8(run.stdout).unwrap();
    let actual = stdout.strip_suffix('\n').unwrap();
    let manual = "empty: rejected\n";
    let put = |p: &str, s: &str| fs::write(root.join(p), s).unwrap();
    let save = |p: &str, v: &Value| put(p, &v.to_string());
    let rm = |p: &str| fs::remove_file(root.join(p)).unwrap();
    let index = |r: &Value| save(INDEX, &json!({"schema":1,"rows":[r]}));
    let mut run = json!({"schema":1,"input":"empty","exit_code":run.status.code(),"subject_revision":null,"stdout_path":RAW,"stdout_sha256":hash(stdout.as_bytes()),"document_sha256":hash(manual.as_bytes())});
    let mut row = json!({"claim":"empty order","input":"empty","source_locator":"orders/manual.md:L1","documented_output":"rejected","observed_output":actual,"evidence_refs":[RAW],"subject_revision":null});
    put(RAW, &stdout);
    put(DOC, manual);
    save(RUN, &run);
    index(&row);
    let result = preview(root);
    let claim = &result["claims"][0];
    assert_eq!(result["outcome"], "no norm yet");
    assert_eq!(claim["reflexion"], "DIVERGENCE");
    assert!(claim["proposed"].is_null() && result["subject_revision"].is_null());
    let document = json!({"line":"empty: rejected","document_sha256":run["document_sha256"]});
    let witness = json!({"input":"empty","stdout":stdout,"actual_output":actual,"stdout_path":RAW,"stdout_sha256":run["stdout_sha256"],"subject_revision":null,"run_record":RUN});
    assert_eq!(claim["document_witness"], document);
    assert_eq!(claim["run_witness"], witness);
    save(SIDE, &result);
    assert_eq!(preview(root), result);
    let claim = || preview(root)["claims"][0].clone();
    for (field, val) in [
        ("input", json!("other")),
        ("exit_code", json!(1)),
        ("subject_revision", json!("stale")),
    ] {
        let mut bad = run.clone();
        bad[field] = val;
        save(RUN, &bad);
        assert_eq!(claim()["reflexion"], "unknown");
    }
    save(RUN, &run);
    for (p, good) in [(DOC, manual), (RAW, &stdout)] {
        put(p, "changed\n");
        assert_eq!(claim()["reflexion"], "unknown");
        put(p, good);
    }
    rm(SIDE);
    rm(RUN);
    assert_eq!(claim()["reflexion"], "unknown");
    let mut ghost = row.clone();
    ghost["implementation_absent"] = json!(true);
    ghost["observed_output"] = Value::Null;
    index(&ghost);
    assert_eq!(claim()["reflexion"], "unknown");
    let absence = json!({"schema":1,"source_locator":row["source_locator"],"input":"empty","implementation_path":"orders/submit.rs","subject_revision":null});
    save(ABS, &absence);
    ghost["evidence_refs"] = json!([ABS]);
    index(&ghost);
    assert_eq!(claim()["reflexion"], "GHOST_DOC");
    let propose = |r: &Value, attrs: Value| {
        let mut r = r.clone();
        r["proposed"] = attrs;
        index(&r);
        claim()["proposed"].clone()
    };
    assert!(propose(&ghost, json!({"status":"spec/void","requires":"decision"})).is_null());
    let void = json!({"status":"spec/void"});
    assert_eq!(propose(&ghost, void.clone()), void);
    rm(DOC);
    row["documented_output"] = Value::Null;
    run["document_sha256"] = Value::Null;
    save(RUN, &run);
    index(&row);
    assert_eq!(claim()["reflexion"], "UNDOCUMENTED_CODE");
    let matching = "empty: stored\n";
    put(DOC, matching);
    run["document_sha256"] = json!(hash(matching.as_bytes()));
    save(RUN, &run);
    row["documented_output"] = json!(actual);
    index(&row);
    assert_eq!(claim()["reflexion"], "CONVERGENCE");
    let code = "implementation,verification";
    assert_eq!(claim()["proposed"]["requires"], code);
    for (status, req, terminal) in [
        ("spec/done", "decision", true),
        ("doc/done", "documentation", true),
        ("impl/done", "implementation,verification", false),
        ("spec/done", "unclassified", false),
        ("invalid", "decision", false),
    ] {
        let attrs = json!({"status":status,"requires":req,"audience":"user"});
        let p = propose(&row, attrs);
        assert_eq!(p["terminal"] == "terminal", terminal);
        assert_eq!(p.is_null(), !terminal);
    }
    let base = root.join("orders");
    let key = "orders/discipline/registry/tests-baseline.json";
    fs::create_dir_all(root.join(key).parent().unwrap()).unwrap();
    put(key, "[]");
    assert!(preview(root)["inventory"][key].is_null());
    install(&base);
    assert_eq!(preview(root)["inventory"][key], hash(b"[]"));
}
fn install(base: &Path) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let copy = |rel: &Path| {
        let to = base.join(rel);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(repo.join(rel), to).unwrap();
    };
    copy(Path::new("vibe.lock"));
    fs::write(base.join("vibe.toml"),"[project]\nname='fixture'\nversion='1.0.0'\n[requires.packages]\n'stack:org.vibevm.ai-native/rust-ai-native'='^1'\n").unwrap();
    let protocol = "vibevm/vibespecs/mechanisms/BROWNFIELD-PROTOCOL-v0.1.xml";
    let slots = "core-ai-native rust-ai-native rust-ai-native-lang rust-ai-native-mcp";
    for suffix in slots.split_whitespace() {
        let pkg_dir = format!("vibevm/vibedeps/org.vibevm.ai-native.{suffix}");
        let mut versions: Vec<_> = fs::read_dir(repo.join(&pkg_dir))
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.file_name())
            .collect();
        versions.sort();
        let ver = versions.pop().unwrap();
        let dir = PathBuf::from(&pkg_dir).join(ver);
        for f in [".vibe-slot.toml", "vibe.toml"] {
            copy(&dir.join(f));
        }
        if suffix == "core-ai-native" {
            copy(&dir.join(protocol));
        }
    }
}
