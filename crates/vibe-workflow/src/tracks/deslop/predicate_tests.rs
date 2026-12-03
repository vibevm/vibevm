//! Exercise predicate decisions against captured calls, assertion failures and projected inventory.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE");
use super::{
    material::Member,
    predicates::{self, Index},
    *,
};
use crate::trust::TrustStore;
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::process::Command;
const SOURCE: &str = r#"use std::env;
fn survivor(x:i32, trace:&mut Vec<&str>)->Result<bool,&'static str>{ trace.push("heir"); if x<0 {Err("negative")} else {Ok(x>=7)} }
fn forward(x:i32, trace:&mut Vec<&str>)->Result<bool,&'static str>{trace.push("old");survivor(x,trace)}
fn main(){let args:Vec<_>=env::args().skip(1).collect();let route=args[0].as_str();let variant=args[1].as_str();let x:i32=args[2].parse().unwrap();let mut trace=vec![]; let mut events=vec![];
let configured=include_str!("config").trim();let registry=[("clock",forward as fn(_, &mut Vec<_>)->_)];
let actual=match (route,variant){(_,"heir")=>survivor(x,&mut trace),("public",_)=>forward(x,&mut trace),("config",_) if configured=="clock"=>forward(x,&mut trace),("dynamic",_)=>{if variant=="extra"{events.push("audit");}registry[0].1(x,&mut trace)},_=>panic!("unknown")};
println!("{:?}|{}|{}",actual,events.join(","),trace.join(","));}
"#;
fn ok(v: Value) -> bool {
    v["eligible"] == true
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE",
    r = 1
)]
fn deslop_pass_predicates() {
    let stage = Stage::new().unwrap();
    let p = Project::open(&stage.0).unwrap();
    p.write_atomic("main.rs", SOURCE.as_bytes()).unwrap();
    p.write_atomic("config", b"clock").unwrap();
    let compile = |args: &[&str]| {
        let mut cmd = Command::new("rustc");
        cmd.current_dir(&stage.0).args(args);
        assert!(cmd.status().unwrap().success());
    };
    let run_bin =
        |bin: &str, args: &[&str]| Command::new(stage.0.join(bin)).args(args).output().unwrap();
    compile(&["main.rs", "-o", "probe"]);
    let track = |version: &str| {
        let mut rows = json!({});
        for path in ["public", "config", "dynamic"] {
            for x in ["-1", "7", "8"] {
                let o = run_bin("probe", &[path, version, x]);
                assert!(o.status.success());
                let text = String::from_utf8(o.stdout).unwrap();
                let parts: Vec<_> = text.trim().split('|').collect();
                assert_eq!(parts.len(), 3);
                let trace = parts[2].split(',').collect::<Vec<_>>();
                assert_eq!(trace.len(), if version == "heir" { 1 } else { 2 });
                rows[format!("{path}/{x}")] = json!({"expected":x,"trace":trace,"result":parts[0],"effects":parts[1].split(',').filter(|s|!s.is_empty()).collect::<Vec<_>>()});
            }
        }
        rows
    };
    let key = Ed25519KeyPair::from_seed_unchecked(&[18; 32]).unwrap();
    let trust = TrustStore::test_anchor("owner", key.public_key().as_ref().try_into().unwrap());
    let check = |pass: &str, d: &str, id: &str, heir: &str, c: Value, b: &Index, a: &Index| {
        let mut m:Member=serde_json::from_value(json!({"id":id,"pass":pass,"disposition":d,"successor":heir,"evidence":[],"retirement_reason":"obsolete"})).unwrap();
        let binding = json!([b, a, sha256(SOURCE.as_bytes())]);
        let sig = key.sign(&predicates::frame(&m, &binding, &c).unwrap());
        let bytes=serde_json::to_vec(&json!({"capture":c,"signature":sig.as_ref().iter().map(|x|format!("{x:02x}")).collect::<String>()})).unwrap();
        let h = sha256(&bytes);
        let path = format!("evidence/deslop/{h}");
        p.write_atomic(&path, &bytes).unwrap();
        let read = p.read_source_bytes(&path).unwrap().unwrap();
        assert_eq!(read, bytes);
        m.witness = Some(h.clone());
        m.evidence.push(h.clone());
        let blobs = [(h, read)].into();
        let images = [b, a, a];
        assert!(!ok(predicates::classify(
            &m,
            images,
            &blobs,
            &Value::Null,
            &trust
        )));
        let result = predicates::classify(&m, images, &blobs, &binding, &trust);
        let source = p.read_source_bytes("main.rs").unwrap().unwrap();
        assert_eq!(source, SOURCE.as_bytes());
        result
    };
    let row = json!({"live":true});
    let b: Index = [("old".into(), row.clone()), ("heir".into(), row.clone())].into();
    let a: Index = [("heir".into(), row.clone())].into();
    let run = |x: Value, y: Value, z: Value| json!({"original":x,"survivor":y,"final_runs":z});
    let good = || track("heir");
    let mut calls = run(track("forward"), good(), good());
    let code = |c| check("dce", "merge-duplicate", "old", "heir", c, &b, &a);
    assert!(ok(code(calls.clone())));
    let extra = code(run(track("extra"), good(), good()));
    assert_eq!(extra["disposition"], "essential-contract");
    calls["unresolved"] = json!(["indirect callback"]);
    assert_eq!(code(calls)["disposition"], "defer-unchanged");
    let tests = r#"const MOCK:bool=true; fn real(x:i32)->bool{x>=7}
#[test] fn clone_a(){assert!(real(7),"boundary");assert!(real(8),"boundary");}
#[test] fn clone_b(){assert!(real(7),"boundary");assert!(real(8),"boundary");}
#[test] fn near(){assert!(real(8),"boundary");}
#[test] fn mirror(){assert!(MOCK,"boundary");}
"#;
    let mut runs = BTreeMap::new();
    let lines: Vec<_> = tests.lines().collect();
    let kept = [lines[0], lines[2]].join("\n");
    let suite = ["clone_a", "clone_b", "near", "mirror"];
    let cases = ["intended", "mutant:equality", "mutant:later"];
    for (case, op) in cases.into_iter().zip([">=7", ">7", ">8"]) {
        for (src, names) in [(tests, &suite[..]), (kept.as_str(), &suite[1..2])] {
            p.write_atomic("suite.rs", src.replace(">=7", op).as_bytes())
                .unwrap();
            compile(&["--test", "suite.rs", "-o", "suite"]);
            for name in names {
                let o = run_bin("suite", &[name, "--exact"]);
                let text = String::from_utf8(o.stdout).unwrap();
                assert!(text.contains("running 1 test"));
                assert!(o.status.success() || text.contains("\nboundary\n"));
                let outcomes = ["failed:boundary", "ok"];
                let result = outcomes[usize::from(o.status.success())];
                let label = if names.len() == 1 { "after" } else { *name };
                let r = runs.entry(label).or_insert(json!({}));
                r[format!("boundary/{case}")] =
                    json!({"result":result,"expected":"boundary","trace":[name],"effects":[]});
            }
        }
    }
    let dispositions = ["merge-duplicate", "essential-contract", "retire-zombie"];
    for (name, d) in ["clone_a", "near", "mirror"].into_iter().zip(dispositions) {
        let b = [(name.into(), row.clone()), ("clone_b".into(), row.clone())].into();
        let a = [("clone_b".into(), row.clone())].into();
        let [x, y, z] = [name, "clone_b", "after"].map(|n| runs[n].clone());
        let c = run(x, y, z);
        let r = check("dte", d, name, "clone_b", c.clone(), &b, &a);
        assert_eq!(r["disposition"], d);
        assert_eq!(r["eligible"], d != "essential-contract");
        assert!(!ok(check("dte", d, name, "clone_b", c, &b, &Index::new())));
    }
    let test = |c, b: &Index, a: &Index| check("dte", "retire-zombie", "old", "", c, b, a);
    let skip = test(json!({"platform_skip":"requires macOS"}), &b, &a);
    assert_eq!(skip["disposition"], "essential-contract");
    let disabled = json!({"unresolved":["disabled only test"]});
    assert!(!ok(test(disabled, &b, &a)));
    assert!(ok(test(json!({"retired":"obsolete"}), &b, &a)));
    let mut orphan = b.clone();
    orphan.get_mut("old").unwrap()["edges"] = json!([["verifies", "heir"]]);
    assert!(!ok(test(json!({"retired":"obsolete"}), &orphan, &a)));
    spec_cases(&check);
}
type Check<'a> = dyn Fn(&str, &str, &str, &str, Value, &Index, &Index) -> Value + 'a;
fn spec_cases(check: &Check<'_>) {
    const RETAIN: &str = "essential-contract";
    const DESIGN: &str = "demote-to-design";
    let file = "vibevm/vibespecs/common/RULE.xml";
    let base = "spec://org.fixture/p/common/RULE#";
    let [id, heir] = ["A", "B"].map(|s| format!("{base}{s}"));
    let attr =
        r#"status="spec/done" audience="dev" action="continue" actionstage="spec" ref="old""#;
    let req = r#"requires="implementation,verification""#;
    let doc = |meta: &str, body: &str| {
        format!(
            r#"<spec xmlns="https://vibevm.org/spec/1"><Scope title="Scope"><p><A fact="true" {meta}>{body}</A></p><p><B fact="true" status="spec/done" requires="decision">Heir</B></p><Guard title="Guard"/></Scope></spec>"#
        )
    };
    let inventory = |s: String| {
        let stage = Stage::new().unwrap();
        let p = Project::open(&stage.0).unwrap();
        p.write_atomic(file, s.as_bytes()).unwrap();
        let rs = "tests/guard.rs";
        p.write_atomic(rs,format!("#[spec(verifies=\"{id}\")] #[spec(verifies=\"{heir}\")] #[test] fn boundary(){{assert!(7>=7);}}").as_bytes()).unwrap();
        let sources = [file.into(), rs.into()].into();
        cohort::inventory(&p, &Default::default(), "org.fixture/p", &sources).unwrap()
    };
    let b = inventory(doc(&format!("{attr} {req}"), "Boundary and equality"));
    let guard = b.keys().find(|k| k.starts_with("tests/guard.rs#")).unwrap();
    let obligations = json!({"boundary":guard,"exception:equality":guard});
    let c = json!({"obligations":obligations,"preserved":obligations});
    let spec = |d, h: &str, c, b: &Index, a: &Index| check("dse", d, &id, h, c, b, a);
    for edit in [
        doc(&format!("{attr} {req}"), "Boundary includes equality"),
        doc(&format!("{attr} {req}"), "Boundary and equality")
            .replace("title=\"Scope\"", "title=\"New Scope\""),
    ] {
        let missing = inventory(edit.replace(req, ""));
        assert!(ok(spec(RETAIN, &id, c.clone(), &b, &inventory(edit))));
        assert!(!ok(spec(RETAIN, &id, c.clone(), &b, &missing)));
    }
    for d in ["retire-zombie", "merge-duplicate", "tautology-drop"] {
        let tomb = format!(r#"status="spec/void" ref="{heir}""#);
        let t = inventory(doc(&tomb, "Obsolete"));
        let evidence = match d {
            "retire-zombie" => json!({"retired":"obsolete"}),
            "tautology-drop" => json!({"tautology":"p or not p"}),
            _ => c.clone(),
        };
        let mut old = b.clone();
        let mut t = t;
        if d != "merge-duplicate" {
            old.remove(guard);
            t.remove(guard);
        }
        assert!(ok(spec(d, &heir, evidence.clone(), &old, &t)));
        let mut bad = t.clone();
        bad.get_mut(&id).unwrap()["raw"]["requires"] = "decision".into();
        assert!(!ok(spec(d, &heir, evidence, &old, &bad)));
        if d == "merge-duplicate" {
            let mut loss = c.clone();
            loss["preserved"] = json!({"boundary":guard});
            assert!(!ok(spec(d, &heir, loss, &b, &t)));
            let mut old = b.clone();
            let verifier = json!({"live":true,"edges":[["verifies",id]]});
            old.insert("old_test".into(), verifier);
            assert!(!ok(spec(d, &heir, c.clone(), &old, &t)));
        }
    }
    for terminal in ["decision", "specification"] {
        let mut proof = c.clone();
        proof["design"] = terminal.into();
        let meta = format!(r#"{attr} requires="{terminal}""#);
        let a = inventory(doc(&meta, "Design record"));
        assert!(ok(spec(DESIGN, &id, proof.clone(), &b, &a)));
        assert!(!ok(spec(DESIGN, &id, proof, &b, &b)));
    }
    let conflict = json!({"conflict":{"spec":"inclusive","test":"strict","code":"inclusive"}});
    let r = spec("drift-conflict", "", conflict, &b, &b);
    assert_eq!(r["owner_gate"], "architectural");
    assert!(!ok(r));
}
