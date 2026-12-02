use serde_json::{Value, json};
use std::{fs, path::Path, process::Output};
use vibe_test_support::vibe;

const ROOT: &str =
    "[project]\nname = \"mono\"\nversion = \"0.0.1\"\n\n[workspace]\nmembers = [\"a\", \"b\"]\n";
const ROOT_WITH_C: &str = "[project]\nname = \"mono\"\nversion = \"0.0.1\"\n\n[workspace]\nmembers = [\"a\", \"b\", \"c\"]\n";
const A_BEFORE: &str = "# the package being renamed\n[package]\ngroup = \"org.old\" # keep this comment\nname = \"foo\"\nkind = \"flow\"\nversion = \"0.1.0\"\n";
const A_AFTER: &str = "# the package being renamed\n[package]\ngroup = \"org.new\" # keep this comment\nname = \"bar\"\nkind = \"flow\"\nversion = \"0.1.0\"\n";
const B_BEFORE: &str = "[package]\ngroup = \"org.example\"\nname = \"user\"\nkind = \"flow\"\nversion = \"0.1.0\"\n\n# uses org.old/foo through a path dependency\n[requires.packages]\n\"flow:org.old/foo\" = { path = \"../a\", version = \"^0.1\" }\n";
const B_AFTER: &str = "[package]\ngroup = \"org.example\"\nname = \"user\"\nkind = \"flow\"\nversion = \"0.1.0\"\n\n# uses org.old/foo through a path dependency\n[requires.packages]\n\"flow:org.new/bar\" = { path = \"../a\", version = \"^0.1\" }\n";
const C: &str =
    "[package]\ngroup = \"org.new\"\nname = \"bar\"\nkind = \"flow\"\nversion = \"0.1.0\"\n";
const OLD: &str = "org.old/foo";
const NEW: &str = "org.new/bar";
fn write_fixture(root: &Path, extra_member: bool) {
    fs::write(
        root.join("vibe.toml"),
        if extra_member { ROOT_WITH_C } else { ROOT },
    )
    .unwrap();
    for (dir, text) in [("a", A_BEFORE), ("b", B_BEFORE), ("c", C)] {
        if dir == "c" && !extra_member {
            continue;
        }
        fs::create_dir(root.join(dir)).unwrap();
        fs::write(root.join(dir).join("vibe.toml"), text).unwrap();
    }
}
fn run(root: &Path, json: bool, new: &str, flags: &[&str]) -> Output {
    let mut cmd = vibe();
    cmd.current_dir(root);
    if json {
        cmd.arg("--json");
    }
    cmd.args(["refactor", "rename-package", OLD, new])
        .args(flags)
        .output()
        .unwrap()
}
fn report(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"))
}
fn scope(r: &Value) {
    assert_eq!(r["scope"]["census"], "bounded");
    assert_eq!(r["scope"]["operation"], "package-coordinate");
    assert_eq!(r["scope"]["project_complete"], false);
    assert_eq!(r["scope"]["declared"], json!(["workspace-manifests"]));
    assert_eq!(
        r["scope"]["excluded"],
        json!([
            "non-key-manifest-references",
            "native-spec-uris",
            "source-code",
            "external-profiles",
            "outside-workspace",
            "generated-materializations"
        ])
    );
}
fn snapshot(p: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = vec![];
    for e in fs::read_dir(p).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            out.extend(snapshot(&path));
        } else {
            out.push((path.clone(), fs::read(path).unwrap()));
        }
    }
    out.sort();
    out
}
#[test]
fn manifest_dry_run_lists_edits() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    write_fixture(p, false);
    let before = snapshot(p);
    let o = run(p, true, NEW, &["--dry-run"]);
    assert!(o.status.success(), "{o:?}");
    let r = report(&o);
    scope(&r);
    assert_eq!(r["scope"]["complete_within_declared"], true);
    assert_eq!(r["command"], "refactor rename-package");
    assert_eq!(r["from"], OLD);
    assert_eq!(r["to"], NEW);
    assert_eq!(r["dry_run"], true);
    assert_eq!(r["applied"], false);
    assert_eq!(
        r["edits"],
        json!([{"path":"a/vibe.toml","kind":"manifest","occurrences":2},{"path":"b/vibe.toml","kind":"manifest","occurrences":1}])
    );
    assert_eq!(
        r["untouched"],
        json!([{"path":"b/vibe.toml","reason":"unrewritten-manifest-field"}])
    );
    assert_eq!(r["effect"]["state"], "not-started");
    assert_eq!(r["effect"]["written"], json!([]));
    assert_eq!(
        r["effect"]["pending"],
        json!(["a/vibe.toml", "b/vibe.toml"])
    );
    assert_eq!(before, snapshot(p));
    let deps = p.join(vibe_core::layout::current_vibedeps_root());
    fs::create_dir_all(&deps).unwrap();
    fs::write(deps.join("sentinel"), OLD).unwrap();
    fs::write(p.join("vibe.lock"), format!("package = []\n[meta]\ngenerated_by = 'vibe-test'\ngenerated_at = '2026-08-20T00:00:00Z'\nschema_version = {}\n", vibe_core::manifest::CURRENT_SCHEMA_VERSION)).unwrap();
    let before = snapshot(p);
    let o = run(p, true, NEW, &["--dry-run"]);
    assert!(o.status.success(), "{o:?}");
    assert_eq!(report(&o)["untouched"].as_array().unwrap().len(), 3);
    assert_eq!(before, snapshot(p));
}
#[test]
fn manifest_conflict_is_refused() {
    for case in ["holder", "collision", "duplicate", "versioned"] {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        write_fixture(p, matches!(case, "holder" | "duplicate"));
        match case {
            "versioned" => fs::write(
                p.join("b/vibe.toml"),
                B_BEFORE.replace("flow:org.old/foo", "flow:org.old/foo@^0.1"),
            )
            .unwrap(),
            "duplicate" => fs::write(p.join("c/vibe.toml"), A_BEFORE).unwrap(),
            "collision" => fs::write(
                p.join("b/vibe.toml"),
                format!("{B_BEFORE}\"flow:org.new/bar\" = \"^0.1\"\n"),
            )
            .unwrap(),
            _ => {}
        }
        let before = snapshot(p);
        let out = run(p, false, NEW, &[]);
        assert_eq!(out.status.code(), Some(1));
        if case == "versioned" {
            assert!(
                String::from_utf8_lossy(&out.stderr)
                    .contains("version constraint must be the value")
            );
        }
        if case == "holder" {
            assert!(
                String::from_utf8_lossy(&out.stderr)
                    .contains("`org.new/bar` is already declared by workspace node `c`"),
                "{out:?}"
            );
        }
        let o = run(p, true, NEW, &[]);
        let r = report(&o);
        scope(&r);
        assert_eq!(r["ok"], false);
        assert_eq!(r["effect"]["state"], "not-started");
        assert_eq!(r["effect"]["written"], json!([]));
        assert_eq!(before, snapshot(p));
    }
}
#[test]
fn manifest_apply_rewrites_and_rerun_is_noop() {
    for new in [NEW, "org.new/foo", "org.old/bar"] {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        write_fixture(p, false);
        let (group, name) = new.split_once('/').unwrap();
        let o = run(p, true, new, &[]);
        assert!(o.status.success(), "{o:?}");
        let r = report(&o);
        scope(&r);
        assert_eq!(r["effect"]["state"], "complete");
        assert_eq!(r["applied"], true);
        assert_eq!(
            r["effect"]["written"],
            json!(["a/vibe.toml", "b/vibe.toml"])
        );
        assert_eq!(r["effect"]["pending"], json!([]));
        assert_eq!(
            fs::read_to_string(p.join("a/vibe.toml")).unwrap(),
            A_AFTER
                .replace("org.new", group)
                .replace("\"bar\"", &format!("\"{name}\""))
        );
        let expected = B_AFTER.replace(NEW, new);
        assert_eq!(fs::read_to_string(p.join("b/vibe.toml")).unwrap(), expected);
        let before = snapshot(p);
        let o = run(p, true, new, &[]);
        assert!(o.status.success(), "{o:?}");
        let r = report(&o);
        assert_eq!(r["edits"], json!([]));
        assert_eq!(r["applied"], false);
        assert_eq!(r["effect"]["state"], "complete");
        assert_eq!(before, snapshot(p));
    }
}
