//! SQL and isolated evaluator contract witnesses.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use jsonslug::{
    CollectionSpec, EvalLimits, EvalRunner, ExecutionPlan as P, JsonslugError as E, QueryResult,
    Store,
};
use serde_json::{Value, json};
use std::path::Path;
use tempfile::TempDir;
fn setup() -> (TempDir, Store) {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let dir = builder.tempdir().unwrap();
    let db = Store::open(&dir.path().join("private/store.db")).unwrap();
    (dir, db)
}
fn write(db: &mut Store, doc: Value) {
    let spec = CollectionSpec {
        name: "c".into(),
        index_paths: vec!["v".into()],
        fts_paths: vec!["text".into()],
    };
    db.write_json(&serde_json::to_vec(&doc).unwrap(), &[spec], None)
        .unwrap();
}
fn q(db: &mut Store, filter: &str, r: &EvalRunner) -> Result<QueryResult, E> {
    db.query(filter, None, r, Default::default())
}
// Wave 3 supplies the actual CLI. This test harness exposes its worker function via
// an exec-only adapter, so the PID killed on timeout is the Rust worker itself.
#[cfg(unix)]
fn helper(dir: &Path, prelude: &str) -> EvalRunner {
    use std::os::unix::fs::PermissionsExt;
    let exe = std::env::current_exe().unwrap();
    let path = dir.join("test-worker");
    let script = format!(
        "#!/bin/sh\n{prelude}\nexec 3>&1\nexec '{}' --exact jsl2_worker_entry --nocapture >/dev/null\n",
        exe.display().to_string().replace('\'', "'\\''")
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    EvalRunner::Subprocess(path)
}
#[cfg(unix)]
#[test]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: dup2 maps the test adapter's inherited protocol descriptor onto stdout in the dedicated test process; no memory pointers are involved"
)]
fn jsl2_worker_entry() {
    if !std::env::args().any(|a| a == "--exact") {
        return;
    } // The harness banner goes to /dev/null, not the framed protocol.
    #[allow(unsafe_code)]
    let fd = unsafe { libc::dup2(3, 1) };
    if fd < 0 {
        return;
    }
    std::process::exit(i32::from(jsonslug::run_eval_worker_stdio().is_err()))
}
#[cfg(unix)]
#[test]
fn jsl2_differential() {
    let (dir, mut db) = setup();
    let runner = helper(dir.path(), "");
    let items = json!({"a":{"v":"42"},"b":{"v":42},"c":{"v":true},"d":{"v":1},"e":{},"f":{"v":null},"g":{"v":9007199254740991i64},"h":{"v":9007199254740993i64},"x.y[z]\"":{"v":false}});
    write(&mut db, json!({"c":items}));
    for lit in [
        "42",
        "\"42\"",
        "true",
        "1",
        "null",
        "9007199254740991",
        "9007199254740993",
    ] {
        for op in ["==", "!=", "<", ">"] {
            let f = format!(".c[] | select(.v {op} {lit})");
            let sql = q(&mut db, &f, &runner).unwrap();
            let oracle = q(&mut db, &format!("({f})"), &runner).unwrap();
            assert_eq!((sql.plan, oracle.plan), (P::SqlIndex, P::JaqEval));
            assert_eq!(sql.values, oracle.values, "{f}");
        }
    }
    let f = r#".c["x.y[z]\""].v"#;
    assert_eq!(
        q(&mut db, f, &runner).unwrap().values,
        q(&mut db, &format!("({f})"), &runner).unwrap().values
    );
    for lit in ["9223372036854775808", "18446744073709551615", "-0.0"] {
        let expr = format!(".c[] | select(.v == {lit})");
        assert_eq!(q(&mut db, &expr, &runner).unwrap().plan, P::JaqEval);
        let value: Value = serde_json::from_str(lit).unwrap();
        write(&mut db, json!({"c":{"a":{"v":value},"b":{"v":42}}}));
        assert_eq!(
            q(&mut db, &expr, &runner).unwrap().values,
            vec![json!({"v":value})]
        );
        assert_eq!(
            q(&mut db, ".c[] | select(.v == 42)", &runner).unwrap().plan,
            P::JaqEval
        )
    }
    q(&mut db, "patch(.c.b,{\"v\":null,\"ok\":true})", &runner).unwrap();
    assert_eq!(
        q(&mut db, ".c.b", &runner).unwrap().values,
        vec![json!({"ok":true})]
    );
}
#[cfg(unix)]
#[test]
fn jsl2_worker_rejects_duplicate_response_and_oversized_snapshot() {
    let (dir, mut db) = setup();
    let runner = helper(
        dir.path(),
        "printf '\\000\\000\\000\\000\\017[{\"a\":1,\"a\":2}]'; exit 0",
    );
    assert!(matches!(
        db.eval_write(".", None, &runner, Default::default()),
        Err(E::Json(_))
    ));
    assert_eq!(db.revision().unwrap(), 0);
    let blob = "x".repeat(16 << 20);
    db.write_json(
        &serde_json::to_vec(&json!({"large":blob})).unwrap(),
        &[],
        None,
    )
    .unwrap();
    assert!(matches!(
        db.eval_write(".", None, &runner, Default::default()),
        Err(E::Limit(_))
    ));
}
#[test]
fn jsl2_string_index_and_mutations() {
    let (_dir, mut db) = setup();
    let r = EvalRunner::Unavailable;
    write(
        &mut db,
        json!({"c":{"a":{"v":"alpha"},"b":{"v":"alphabet"},"c":{"v":"beta"}}}),
    );
    for (f, n) in [
        (".c[] | select(.v contains \"pha\")", 2),
        (".c[] | select(.v | startswith(\"beta\"))", 1),
    ] {
        let out = q(&mut db, f, &r).unwrap();
        assert_eq!((out.plan, out.values.len()), (P::SqlIndex, n));
    }
    q(&mut db, "set(.c[\"x.y\"],{\"v\":null})", &r).unwrap();
    q(&mut db, "del(.c.a)", &r).unwrap();
    assert_eq!(
        q(&mut db, ".c | keys", &r).unwrap().values,
        vec![json!(["b", "c", "x.y"])]
    );
    assert!(q(&mut db, "del(._projection)", &r).is_err());
}
#[test]
fn jsl2_literal_fts() {
    let (_dir, mut db) = setup();
    let r = EvalRunner::Unavailable;
    let row = json!({"text":"feat/a-b foo:bar a*b NOT OR quoted café 東京"});
    write(&mut db, json!({"c":{"x":row}}));
    for term in [
        "feat/a-b",
        "foo:bar",
        "a*b",
        "NOT",
        "OR",
        "\"quoted\"",
        "café 東京",
    ] {
        let f = format!("search(c,{},20)", json!(term));
        let out = q(&mut db, &f, &r).unwrap();
        assert_eq!(out.plan, P::SqlFts);
        assert_eq!(out.values, vec![row.clone()], "{term}")
    }
    for term in ["", " -:*\""] {
        assert!(
            q(&mut db, &format!("search(c,{},20)", json!(term)), &r)
                .unwrap()
                .values
                .is_empty()
        )
    }
    for term in [String::from("a\0b"), "x".repeat(4097)] {
        assert!(q(&mut db, &format!("search(c,{},20)", json!(term)), &r).is_err())
    }
}
#[test]
fn jsl2_caps_and_unavailable() {
    let (dir, mut db) = setup();
    let r = EvalRunner::Unavailable;
    assert!(matches!(
        q(&mut db, "map(.)", &r),
        Err(E::BoundedEvalUnavailable)
    ));
    assert!(matches!(
        q(
            &mut db,
            "map(.)",
            &EvalRunner::Subprocess(dir.path().join("missing"))
        ),
        Err(E::BoundedEvalUnavailable)
    ));
    assert!(q(&mut db, ".", &r).is_ok());
    let items = (0..4097)
        .map(|i| (i.to_string(), json!({"v":1,"text":"word"})))
        .collect::<serde_json::Map<_, _>>();
    write(&mut db, json!({"c":items}));
    for f in [
        ".",
        ".c",
        ".c | keys",
        ".c[] | select(.v == 1)",
        "search(c,\"word\",9999)",
    ] {
        assert!(matches!(q(&mut db, f, &r), Err(E::Limit(_))), "{f}")
    }
    assert_eq!(
        q(&mut db, ".c | length", &r).unwrap().values,
        vec![json!(4097)]
    );
    write(
        &mut db,
        json!({"c":{"k":{"v":1,"text":"word","blob":"x".repeat(8<<20)}}}),
    );
    for f in [
        ".",
        ".c",
        ".c.k",
        ".c[] | select(.v == 1)",
        "search(c,\"word\",1)",
    ] {
        assert!(matches!(q(&mut db, f, &r), Err(E::Limit(_))), "{f}")
    }
}
#[cfg(unix)]
#[test]
fn jsl2_worker_limits_and_cas() {
    let (dir, mut db) = setup();
    let runner = helper(dir.path(), "");
    for f in [
        "empty",
        ".,.",
        "[]",
        "{_projection:1}",
        "env",
        "include \"absent\"; .",
        "{a:nan}",
    ] {
        assert!(
            db.eval_write(f, Some(0), &runner, Default::default())
                .is_err(),
            "{f}"
        );
        assert_eq!(db.revision().unwrap(), 0)
    }
    for f in [
        "range(0;4097)".into(),
        "\"x\" * 8388609".into(),
        format!("{}1{}", "(".repeat(129), ")".repeat(129)),
        " ".repeat(65537),
    ] {
        assert!(
            matches!(q(&mut db, &f, &runner), Err(E::Limit(_))),
            "{}",
            f.len()
        )
    }
    let limits = EvalLimits {
        deadline: std::time::Duration::from_millis(100),
    };
    assert!(matches!(
        db.query("last(repeat(1))", None, &runner, limits),
        Err(E::Limit(_))
    ));
    assert_eq!(
        db.eval_write(".ok = true", Some(0), &runner, Default::default())
            .unwrap()
            .revision,
        1
    );
    assert!(matches!(
        db.eval_write(".", Some(0), &runner, Default::default()),
        Err(E::Conflict { .. })
    ));
    let marker = dir.path().join("ready");
    let ack = dir.path().join("continue");
    let runner = helper(
        dir.path(),
        &format!(
            "touch '{}'; while [ ! -e '{}' ]; do sleep 0.01; done",
            marker.display(),
            ack.display()
        ),
    );
    let other = dir.path().join("private/store.db");
    std::thread::scope(|s| {
        s.spawn(|| {
            let start = std::time::Instant::now();
            while !marker.exists() {
                assert!(start.elapsed().as_secs() < 3);
                std::thread::yield_now()
            }
            let mut db = Store::open(&other).unwrap();
            db.write_json(b"{\"other\":1}", &[], None).unwrap();
            std::fs::write(ack, []).unwrap();
        });
        assert!(matches!(
            db.eval_write(".late=1", None, &runner, Default::default()),
            Err(E::Conflict { actual: 2, .. })
        ));
    });
    assert_eq!(db.document().unwrap(), json!({"other":1}));
}
