//! Working observations and immutable policy have deliberately different sources.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-AUTO-CONTROL");
mod common;
use common::org_host::git;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
const ADVISORY: &str = "schema=1\nauto_control='advisory'";
const ENFORCE: &str = "schema=1\nauto_control='enforce-ratchet'";
const POLICY: &str = "vibevm/workflow.toml";
const BASE: &str = "vibevm/slop-ratchet.json";
const INVALID: &str = "WF-INVALID-STATE";
const MISSING: &str = "WF-PREREQUISITE-MISSING";
const REGRESSION: &str = "WF-RATCHET-REGRESSION";
fn put(root: &Path, path: &str, data: &str) {
    fs::write(root.join(path), data).unwrap();
}
fn population(root: &Path, duplicates: usize) {
    let src = (0..=duplicates)
        .map(|i| format!("#[test]\nfn test_{i}() {{ assert_eq!(1, 1); }}\n"))
        .collect::<String>();
    put(root, "suite.rs", &src);
}
fn key() -> Value {
    json!({"metric":"duplicate-test-bodies","scope":".","population":"all-tests","unit":"tests"})
}
fn baseline(n: usize) -> Value {
    let mut r = key();
    r["ceiling"] = json!(n);
    json!({"schema":1,"ceilings":[r]})
}
fn seal(p: &Path) -> String {
    git(p, &["add", "."]);
    git(p, &["commit", "--allow-empty", "-qm", "reviewed fixture"]);
    git(p, &["rev-parse", "HEAD"])
}
fn fixture() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    git(t.path(), &["init", "-q"]);
    fs::create_dir(t.path().join("vibevm")).unwrap();
    put(t.path(), POLICY, ENFORCE);
    put(t.path(), BASE, &baseline(1).to_string());
    t
}
fn scan(root: &Path, args: &[&str], rev: Option<&str>, exit: i32) -> Value {
    let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
    c.current_dir(root)
        .args(["--json", "workflow"])
        .args(args)
        .env_remove("VIBE_SLOP_REVIEWED_REVISION")
        .env_remove("VIBE_SLOP_AUTO_CONTROL");
    c.envs(rev.map(|r| ("VIBE_SLOP_REVIEWED_REVISION", r)));
    let o = c.output().unwrap();
    assert_eq!(o.status.code(), Some(exit), "{o:?}");
    serde_json::from_slice(&o.stdout).unwrap()
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY",
    r = 1
)]
fn trusted_ratchet_cannot_be_raised_by_candidate_observations() {
    let root = fixture();
    let p = root.path();
    let r = seal(p);
    put(p, POLICY, ADVISORY);
    population(p, 2);
    let advisory = scan(p, &["slop"], None, 0);
    let diagnose = scan(p, &["diagnose"], None, 0);
    assert_eq!(advisory["snapshot"], diagnose["domains"][0]["snapshot"]);
    assert_eq!(advisory["auto_control"], "advisory");
    for n in 0..=2 {
        population(p, n);
        let report = scan(p, &["slop"], Some(&r), i32::from(n > 1));
        let row = &report["comparisons"][0];
        assert_eq!(row["measurement"], n);
        assert_eq!(row["ceiling"], 1);
        assert!(row["exception"].is_null());
    }
    put(p, POLICY, ENFORCE);
    assert_eq!(scan(p, &["slop"], None, 1)["code"], MISSING);
    let local = scan(p, &["slop", "--auto-control", "advisory"], Some(&r), 0);
    assert_eq!(local["auto_control"], "advisory");
    put(p, "suite.rs", "#[test] fn unfinished( {");
    let row = &scan(p, &["slop"], Some(&r), 0)["comparisons"][0];
    assert_eq!(row["state"], "unknown");
    assert!(row["measurement"].is_null());
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-AUTO-CONTROL",
    r = 1
)]
fn trusted_ratchet_cannot_be_raised_by_candidate_policy() {
    let root = fixture();
    let p = root.path();
    let mut b = baseline(1);
    let mut e = key();
    e["measurement"] = json!(2);
    e["review_ref"] = json!("review-42");
    let mut alt = b.clone();
    alt["exceptions"] = json!([e]);
    let alt = alt.to_string();
    put(p, "alt.json", &alt);
    put(p, "other.json", &alt);
    b["reviewed_alternates"] = json!([{"path":"alt.json","sha256":vibe_workspace::vibedeps::sha256_bytes(alt.as_bytes())}]);
    put(p, BASE, &b.to_string());
    let rev = seal(p);
    population(p, 2);
    put(
        p,
        POLICY,
        &format!("{ADVISORY}\nratchet_baseline='other.json'"),
    );
    put(p, BASE, &baseline(8).to_string());
    let cli = |args: &[&str], status| scan(p, args, Some(&rev), status);
    assert_eq!(cli(&["slop"], 1)["code"], REGRESSION);
    put(p, BASE, &alt);
    assert_eq!(cli(&["slop"], 1)["code"], REGRESSION);
    let override_args = ["slop", "--baseline", "alt.json"];
    assert_eq!(
        cli(&override_args, 0)["comparisons"][0]["exception"],
        "review-42"
    );
    population(p, 3);
    assert_eq!(cli(&override_args, 1)["code"], REGRESSION);
    for path in ["other.json", "../alt.json", "/abs"] {
        assert_eq!(cli(&["slop", "--baseline", path], 1)["code"], INVALID);
    }
    put(p, POLICY, ENFORCE);
    fs::remove_file(p.join(BASE)).unwrap();
    let rejected = |args: &[&str]| scan(p, args, Some(&seal(p)), 1)["code"].clone();
    assert_eq!(rejected(&["slop"]), MISSING);
    for bad in [
        "{\"schema\":1,\"schema\":1,\"ceilings\":[]}".into(),
        b.to_string().replace("\"ceiling\":1", "\"ceiling\":-1"),
        b.to_string()
            .replace("\"metric\":", "\"metric\":\"bogus\",\"metric\":"),
        b.to_string().replace("\"schema\":1", "\"schema\":2"),
    ] {
        put(p, BASE, &bad);
        assert_eq!(rejected(&["slop"]), INVALID);
    }
    put(p, BASE, &b.to_string());
    put(p, "alt.json", &baseline(9).to_string());
    assert_eq!(rejected(&["slop", "--baseline", "alt.json"]), INVALID);
    put(p, POLICY, "schema=1\nunknown=true");
    assert_eq!(rejected(&["slop"]), INVALID);
}
#[cfg(unix)]
#[test]
fn trusted_ratchet_cannot_be_raised_by_candidate_ci() {
    use std::os::unix::fs::PermissionsExt;
    let root = fixture();
    let p = root.path();
    let rev = seal(p);
    put(p, POLICY, ADVISORY);
    population(p, 2);
    put(p, BASE, &baseline(10).to_string());
    fs::create_dir(p.join("bin")).unwrap();
    put(p, "bin/vibe", "#!/bin/sh\ntouch fake-ran\n");
    fs::set_permissions(p.join("bin/vibe"), fs::Permissions::from_mode(0o755)).unwrap();
    let launcher = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/vibe-slop-check.sh");
    let run = |bin: &str, digest: &str, args: &[&str]| {
        Command::new(&launcher)
            .current_dir(p)
            .args(args)
            .env("PATH", format!("{}:/usr/bin:/bin", p.join("bin").display()))
            .env("VIBE_SLOP_REVIEWED_REVISION", &rev)
            .env("VIBE_SLOP_TRUSTED_BIN", bin)
            .env("VIBE_SLOP_TRUSTED_SHA256", digest)
            .output()
            .unwrap()
    };
    let trusted = tempfile::tempdir().unwrap();
    let local = trusted.path().canonicalize().unwrap().join("vibe");
    let (bin, sha) = if let Some(bin) = std::env::var_os("VIBE_SLOP_TRUSTED_BIN") {
        (
            bin.into_string().unwrap(),
            std::env::var("VIBE_SLOP_TRUSTED_SHA256").unwrap(),
        )
    } else {
        use sha2::{Digest, Sha256};
        fs::copy(env!("CARGO_BIN_EXE_vibe"), &local).unwrap();
        fs::set_permissions(&local, fs::Permissions::from_mode(0o555)).unwrap();
        let mut hash = Sha256::new();
        std::io::copy(&mut fs::File::open(&local).unwrap(), &mut hash).unwrap();
        (
            local.to_str().unwrap().to_owned(),
            format!("{:x}", hash.finalize()),
        )
    };
    let writable = run(
        p.join("bin/vibe").canonicalize().unwrap().to_str().unwrap(),
        &sha,
        &[],
    );
    assert!(!writable.status.success());
    assert!(String::from_utf8_lossy(&writable.stderr).contains("writable comparator"));
    let mismatch = run(&bin, "wrong", &[]);
    assert!(!mismatch.status.success());
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("release digest mismatch"));
    for o in [
        run("", "", &[]),
        run("vibe", "", &[]),
        mismatch,
        run(&bin, &sha, &["--auto-control", "advisory"]),
    ] {
        assert!(!o.status.success());
        assert!(String::from_utf8_lossy(&o.stderr).contains(MISSING));
    }
    for args in [&[][..], &["--baseline", BASE]] {
        let o = run(&bin, &sha, args);
        assert_eq!(o.status.code(), Some(1), "{o:?}");
        let text = String::from_utf8(o.stdout).unwrap();
        let body = text
            .strip_prefix("# Workflow report\n\n```json\n")
            .and_then(|s| s.strip_suffix("\n```\n"));
        assert!(body.is_some(), "{}", String::from_utf8_lossy(&o.stderr));
        let v: Value = serde_json::from_str(body.unwrap()).unwrap();
        assert_eq!(v["code"], REGRESSION);
        assert_eq!(v["comparisons"][0]["measurement"], 2);
        assert_eq!(v["comparisons"][0]["ceiling"], 1);
        assert!(v["snapshot"]["aggregates"].is_array());
    }
    assert!(!p.join("fake-ran").exists());
}
