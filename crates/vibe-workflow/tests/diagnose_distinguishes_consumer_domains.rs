//! End-to-end, side-effect-free observations of isolated consumers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_workflow::diagnose::{Diagnosis, DomainRow, diagnose};
const SEED: &str = r#"[project]
name = "pilot"
group = "org.example"
version = "1.0.0"
process = "vibesdd"
[requires.packages]
"flow:org.vibevm.world/vibesdd" = "=1.0.15"
"#;
const LOCK: &str = "[meta]\nschema_version=7\ngenerated_by='fixture'\ngenerated_at='fixture'\n";
const FACTS: &str = r#"<spec xmlns="https://vibevm.org/spec/1"><section id="Rule" title="Rule" kind="req">
<p><SelfCarried fact="true" status="spec/done" requires="specification">First</SelfCarried></p>
<p><Pending fact="true" status="spec/done" requires="implementation,verification">Second</Pending></p>
<p><Legacy fact="true" status="spec/done">Third</Legacy></p>
<p><Gone fact="true" status="spec/void">Fourth</Gone></p></section></spec>"#;
const DOC: &str = "vibevm/vibespecs/D.xml";
const SRC: &str = "crates/x/src/lib.rs";
fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut result = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            result.insert(p.clone(), None);
            result.extend(snapshot(&p));
        } else {
            result.insert(p.clone(), Some(fs::read(p).unwrap()));
        }
    }
    result
}
fn observe(root: &Path) -> Diagnosis {
    let before = snapshot(root);
    let r = diagnose(root).unwrap();
    assert_eq!(before, snapshot(root), "diagnosis wrote to disk");
    assert_eq!(r.schema, 1);
    r
}
fn one(root: &Path, level: &str) -> DomainRow {
    let mut r = observe(root);
    assert!(!r.mixed);
    assert_eq!(r.domains.len(), 1);
    let row = r.domains.remove(0);
    assert_eq!(row.level, level, "{row:#?}");
    row
}
fn counts(row: &DomainRow, invalid: u64) {
    for (name, n) in [
        ("classified", 2),
        ("terminal", 1),
        ("pending", 1),
        ("unclassified", 1),
        ("void", 1),
        ("invalid-requires-on-void", invalid),
    ] {
        let m = row.health.iter().find(|m| m.scope == name).unwrap();
        assert_eq!((m.count, m.denominator), (Some(n), Some(4)), "{row:#?}");
    }
}
fn h(row: &DomainRow) -> (Option<u64>, Option<u64>) {
    let m = &row.health[0];
    assert_eq!(m.scope, "unresolved-host-edges");
    (m.count, m.denominator)
}
fn git(root: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().trim_end().into()
}
fn record(root: &Path) {
    record_for(root, "org.vibevm.world");
}
fn record_for(root: &Path, group: &str) {
    let slot = root.join(format!("vibevm/vibedeps/{group}.vibesdd/1.0.15"));
    let coord = format!("{group}/vibesdd");
    let inputs = [
        (root, "vibe.toml"),
        (root, "vibe.lock"),
        (root, "specmap.toml"),
        (&slot, "vibe.toml"),
        (&slot, "specmap.toml"),
    ]
    .map(|(r, p)| {
        serde_json::json!({"root":r,"path":p,"sha256":fs::read(r.join(p)).ok().map(|b|format!("{:x}",Sha256::digest(b)))})
    });
    put(
        root,
        ".vibe/specmap-authority.json",
        serde_json::json!({
            "schema": 1,
            "selected_node": ".",
            "workspace_root": root,
            "self_coordinate": "org.example/pilot",
            "self_namespace": "org.example/pilot",
            "node_roots": {},
            "dependencies": [{
                "coordinate": coord,
                "version": "1.0.15",
                "root": slot,
                "spec_roots": [slot.join("vibevm/vibespecs")]
            }],
            "inputs": inputs
        })
        .to_string(),
    );
    git(root, &["add", "."]);
    let tree = git(root, &["write-tree"]);
    let id = git(root, &["commit-tree", &tree, "-m", "fixture"]);
    git(root, &["update-ref", "HEAD", &id]);
}
fn package(root: &Path) {
    package_for(root, "org.vibevm.world");
}
fn package_for(root: &Path, group: &str) {
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15");
    let slot = root.join(format!("vibevm/vibedeps/{group}.vibesdd/1.0.15"));
    let mut hasher = Sha256::new();
    let mut rows = String::new();
    for (p, bytes) in snapshot(&catalog) {
        let Some(mut bytes) = bytes else { continue };
        let path = p
            .strip_prefix(&catalog)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        if path == "vibe.toml" && group != "org.vibevm.world" {
            let text = String::from_utf8(bytes).unwrap().replace(
                "group = \"org.vibevm.world\"",
                &format!("group = \"{group}\""),
            );
            bytes = text.into_bytes();
        }
        hasher.update(path.as_bytes());
        hasher.update([0]);
        hasher.update(&bytes);
        hasher.update([0]);
        put(&slot, &path, &bytes);
        rows += &format!(
            "[[file]]\npath='{path}'\nsha256='{:x}'\n",
            Sha256::digest(&bytes)
        );
        if path.starts_with("skills/") {
            put(root, &format!(".agents/{path}"), &bytes);
        }
    }
    let hash = format!("sha256:{:x}", hasher.finalize());
    put(
        &slot,
        ".vibe-slot.toml",
        format!("schema=1\nspec_format='mixed'\nsource_hash='{hash}'\n{rows}"),
    );
    put(
        root,
        "vibe.lock",
        format!(
            "{LOCK}root_dependencies=['flow:{group}/vibesdd@=1.0.15']\n[[package]]\nkind='flow'\ngroup='{group}'\nname='vibesdd'\nversion='1.0.15'\nsource_url='file:///fixture'\ncontent_hash='{hash}'\n"
        ),
    );
}
fn traced(id: &str) -> String {
    traced_for(id, "org.vibevm.world")
}
fn traced_for(id: &str, group: &str) -> String {
    format!(
        "#[spec(informs = \"spec://org.example/pilot/D#{id}\")]\nfn f() {{}}\n#[spec(implements = \"spec://{group}/vibesdd/D#Foreign\")]\nfn g() {{}}\n"
    )
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
fn diagnose_distinguishes_consumer_domains() {
    if std::env::var_os("DIAGNOSE_ISOLATED").is_none() {
        let o = Command::new(std::env::current_exe().unwrap())
            .args(["diagnose_distinguishes_consumer_domains", "--exact"])
            .env("DIAGNOSE_ISOLATED", "1")
            .env_remove("HOME")
            .env_remove("USERPROFILE")
            .env_remove("VIBE_SETTINGS")
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{} {}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let empty = one(p, "unknown");
    let wire = serde_json::to_value(empty).unwrap();
    assert!(wire["health"][0]["count"].is_null() && wire["health"][0]["denominator"].is_null());
    for (path, level) in [
        ("src/a.rs", "L0a"),
        ("tests/a.rs", "L0b"),
        ("README.md", "L1"),
        ("docs/rfc1.md", "L2"),
        ("AGENTS.md", "L3"),
    ] {
        put(p, path, "");
        one(p, level);
    }
    for (dirs, level) in [
        (&["openspec"][..], "L4a"),
        (&[".specify", "specs"][..], "L4b"),
        (&[".kiro/specs"][..], "L4c"),
    ] {
        let t = tempfile::tempdir().unwrap();
        for dir in dirs {
            fs::create_dir_all(t.path().join(dir)).unwrap();
        }
        one(t.path(), level);
    }
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    put(p, "src/a.rs", [0xff]);
    assert!(!one(p, "unknown").missing.is_empty());
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    for d in ["openspec", ".kiro/specs"] {
        fs::create_dir_all(p.join(d)).unwrap();
    }
    assert_eq!(one(p, "unknown").witnesses, [".kiro/specs", "openspec"]);
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    put(p, "src/a.rs", "");
    put(
        p,
        "native/vibe.toml",
        SEED.split("process =").next().unwrap(),
    );
    put(p, &format!("native/{DOC}"), FACTS);
    fs::create_dir_all(p.join("external/openspec")).unwrap();
    let catalog = "vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/vibe.toml";
    put(
        p,
        catalog,
        "[package]\nname='vibesdd'\ngroup='org.vibevm.world'\nversion='1.0.15'\nkind='flow'\n",
    );
    let mixed = observe(p);
    assert!(mixed.mixed);
    assert_eq!(
        mixed
            .domains
            .iter()
            .map(|r| (r.domain.as_str(), r.level.as_str()))
            .collect::<Vec<_>>(),
        [(".", "L0a"), ("external", "L4a"), ("native", "L5")]
    );
    assert_eq!(mixed.domains[0].witnesses, ["src/a.rs"]);
    assert_eq!(mixed.domains[0].published, [catalog]);
    counts(&mixed.domains[2], 0);
    put(p, "child/Cargo.toml", "");
    put(p, "child/README.md", "");
    assert!(
        observe(p)
            .domains
            .iter()
            .any(|r| r.domain == "child" && r.level == "L1")
    );
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    put(p, DOC, FACTS);
    put(p, "vibe.toml", SEED.split("process =").next().unwrap());
    counts(&one(p, "L5"), 0);
    put(
        p,
        DOC,
        FACTS.replace(
            "status=\"spec/void\"",
            "status=\"spec/void\" requires=\"specification\"",
        ),
    );
    let bad = one(p, "L5");
    counts(&bad, 1);
    assert!(
        bad.health
            .iter()
            .any(|m| m.witness.as_deref() == Some("vibevm/vibespecs/D.xml#Gone"))
    );
    put(p, DOC, FACTS);
    put(p, "vibe.toml", SEED.replace("1.0.15", "1.0.14"));
    counts(&one(p, "L6"), 0);
    put(p, "vibe.toml", SEED);
    assert_eq!(h(&one(p, "unknown")), (None, None));
    put(p, "vibe.lock", LOCK);
    counts(&one(p, "L6"), 0);
    package(p);
    put(p, ".gitignore", "/vibevm/vibedeps/\n/.agents/\n");
    put(p, SRC, traced("Rule"));
    put(
        p,
        "specmap.toml",
        "namespace='org.example/pilot'\nscan_roots=['crates/x']\nspec_roots=['vibevm/vibespecs']\n[[external_specs]]\nnamespace='org.vibevm.world/vibesdd'\nroot='vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.15/vibevm/vibespecs'\n",
    );
    git(p, &["init", "-q"]);
    record(p);
    let lock = vibe_core::manifest::Lockfile::read(p.join("vibe.lock")).unwrap();
    assert_eq!(lock.packages.len(), 1);
    let slot = p.join("vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.15");
    let rec = vibe_workspace::vibedeps::read_slot_record(&slot).unwrap();
    assert_eq!(
        rec.source_hash,
        vibe_workspace::vibedeps::compute_recorded_payload_hash(&slot, &rec.files).unwrap()
    );
    let (map, witness) = vibe_trace::docscan::observed_host_map(p).unwrap();
    assert!(!witness.incomplete, "{witness:?}");
    assert_eq!(map.edges.len(), 2);
    let current = one(p, "L7");
    counts(&current, 0);
    assert_eq!(h(&current), (Some(0), Some(1)));
    assert_eq!(current.installed.len(), 7);
    let projected = ".agents/skills/vibesdd-build/SKILL.md";
    let bytes = fs::read(p.join(projected)).unwrap();
    put(p, projected, "stale");
    counts(&one(p, "L6"), 0);
    put(p, projected, bytes);
    put(p, SRC, traced("Missing"));
    assert_eq!(h(&one(p, "unknown")), (None, None));
    record(p);
    assert_eq!(h(&one(p, "unknown")), (Some(1), Some(1)));
    put(p, SRC, traced("Rule"));
    put(
        p,
        "vibe.toml",
        SEED.replace("process = \"vibesdd\"", "process = \"other\""),
    );
    put(
        p,
        "vibevm/vibespecs/changes/local/change.toml",
        "[metadata]\nprocess='vibesdd'\n",
    );
    record(p);
    let other = one(p, "unknown");
    assert_eq!(other.project_process.as_deref(), Some("other"));
    assert_eq!(other.change_overrides["local"], "vibesdd");
    assert_eq!(other.installed, current.installed);
    fs::remove_file(p.join("specmap.toml")).unwrap();
    put(p, "specmap.json", "{}");
    record(p);
    assert_eq!(h(&one(p, "unknown")), (None, None));
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    put(
        p,
        "vibe.toml",
        format!(
            "{}\n[[project.sources]]\ndirectory='openspec'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='external'\n",
            SEED.split("process =").next().unwrap()
        ),
    );
    put(p, "openspec/README.md", "");
    put(p, DOC, FACTS);
    let hybrid = observe(p);
    assert!(hybrid.mixed);
    assert_eq!(
        hybrid
            .domains
            .iter()
            .map(|r| r.level.as_str())
            .collect::<Vec<_>>(),
        ["L5", "L4a"]
    );
}

fn setup_vibesdd_fixture(p: &Path, manifest_group: &str, lock_group: &str) {
    put(p, DOC, FACTS);
    put(
        p,
        "vibe.toml",
        SEED.replace("org.vibevm.world", manifest_group),
    );
    package_for(p, lock_group);
    put(p, ".gitignore", "/vibevm/vibedeps/\n/.agents/\n");
    put(p, SRC, traced_for("Rule", lock_group));
    put(
        p,
        "specmap.toml",
        format!(
            "namespace='org.example/pilot'\nscan_roots=['crates/x']\nspec_roots=['vibevm/vibespecs']\n[[external_specs]]\nnamespace='{lock_group}/vibesdd'\nroot='vibevm/vibedeps/{lock_group}.vibesdd/1.0.15/vibevm/vibespecs'\n"
        ),
    );
    git(p, &["init", "-q"]);
    record_for(p, lock_group);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
fn diagnose_supports_sdd_and_legacy_vibesdd_and_detects_cross_group_drift() {
    if std::env::var_os("DIAGNOSE_ISOLATED").is_none() {
        let o = Command::new(std::env::current_exe().unwrap())
            .args([
                "diagnose_supports_sdd_and_legacy_vibesdd_and_detects_cross_group_drift",
                "--exact",
            ])
            .env("DIAGNOSE_ISOLATED", "1")
            .env_remove("HOME")
            .env_remove("USERPROFILE")
            .env_remove("VIBE_SETTINGS")
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{} {}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        return;
    }
    // Catalog scans both org.vibevm.sdd/vibesdd and org.vibevm.world/vibesdd, matching each
    // directory's expected group and sorting published entries deterministically.
    let catalog = tempfile::tempdir().unwrap();
    put(catalog.path(), "src/a.rs", "");
    let sdd_cat = "vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.15/vibe.toml";
    let legacy_cat = "vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/vibe.toml";
    let mismatched_cat = "vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.14/vibe.toml";
    put(
        catalog.path(),
        sdd_cat,
        "[package]\nname='vibesdd'\ngroup='org.vibevm.sdd'\nversion='1.0.15'\nkind='flow'\n",
    );
    put(
        catalog.path(),
        legacy_cat,
        "[package]\nname='vibesdd'\ngroup='org.vibevm.world'\nversion='1.0.15'\nkind='flow'\n",
    );
    put(
        catalog.path(),
        mismatched_cat,
        "[package]\nname='vibesdd'\ngroup='org.vibevm.world'\nversion='1.0.14'\nkind='flow'\n",
    );
    assert_eq!(one(catalog.path(), "L0a").published, [sdd_cat, legacy_cat]);

    // (a) Primary org.vibevm.sdd/vibesdd@1.0.15 classifies as L7.
    let sdd = tempfile::tempdir().unwrap();
    setup_vibesdd_fixture(sdd.path(), "org.vibevm.sdd", "org.vibevm.sdd");
    let sdd_row = one(sdd.path(), "L7");
    counts(&sdd_row, 0);
    assert_eq!(h(&sdd_row), (Some(0), Some(1)));
    assert_eq!(sdd_row.installed.len(), 7);

    // (b) Legacy org.vibevm.world/vibesdd@1.0.15 continues to classify as L7.
    let legacy = tempfile::tempdir().unwrap();
    setup_vibesdd_fixture(legacy.path(), "org.vibevm.world", "org.vibevm.world");
    let legacy_row = one(legacy.path(), "L7");
    counts(&legacy_row, 0);
    assert_eq!(h(&legacy_row), (Some(0), Some(1)));

    // (c) Cross-group drift: manifest requires org.vibevm.sdd/vibesdd@=1.0.15 while lock holds
    // org.vibevm.world/vibesdd@1.0.15 -> MUST classify as L6 (drift), never L7.
    let drift = tempfile::tempdir().unwrap();
    setup_vibesdd_fixture(drift.path(), "org.vibevm.sdd", "org.vibevm.world");
    let drift_row = one(drift.path(), "L6");
    counts(&drift_row, 0);

    // Reverse cross-group drift also classifies as L6.
    let rev_drift = tempfile::tempdir().unwrap();
    setup_vibesdd_fixture(rev_drift.path(), "org.vibevm.world", "org.vibevm.sdd");
    let rev_drift_row = one(rev_drift.path(), "L6");
    counts(&rev_drift_row, 0);
}
