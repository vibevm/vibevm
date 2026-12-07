specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY");

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("vibe-workflow-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, rel: &str, content: &str) {
        let p = self.0.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&p, content).expect("write fixture file");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY"
)]
#[test]
fn streamed_slop_digest_matches_json_bytes_and_is_deterministic() {
    let dir = TempDir::new("streamed-digest");
    let specmap = "namespace = \"org.example/demo\"\n";
    let xml = "<spec><fact id=\"F-1\" requires=\"implementation\">The service must respond cleanly.</fact></spec>\n";
    let rust = "pub fn alpha() {\n    let x = 1;\n    let _ = x;\n}\n";

    dir.write("specmap.toml", specmap);
    dir.write("vibevm/vibespecs/common/PROP-001.xml", xml);
    dir.write("src/lib.rs", rust);

    let mut files = BTreeMap::new();
    files.insert("specmap.toml".to_owned(), specmap.to_owned());
    files.insert("src/lib.rs".to_owned(), rust.to_owned());
    files.insert(
        "vibevm/vibespecs/common/PROP-001.xml".to_owned(),
        xml.to_owned(),
    );

    let expected =
        vibe_workspace::vibedeps::sha256_bytes(&serde_json::to_vec(&files).expect("serialize"));

    let snap1 = vibe_workflow::slop::snapshot(dir.path(), ".", "").expect("first snapshot");
    let snap2 = vibe_workflow::slop::snapshot(dir.path(), ".", "").expect("second snapshot");

    assert!(!snap1.aggregates.is_empty());
    for agg in &snap1.aggregates {
        assert_eq!(agg.source_sha256.as_deref(), Some(expected.as_str()));
    }
    assert_eq!(
        serde_json::to_string(&snap1).expect("json 1"),
        serde_json::to_string(&snap2).expect("json 2"),
    );
}

#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY"
)]
#[test]
fn slop_folds_cargo_workspace_members_and_skips_nested_git_worktrees() {
    let dir = TempDir::new("workspace-and-wt");

    dir.write("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
    dir.write(
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    dir.write(
        "crates/a/src/lib.rs",
        "pub fn first() { let x = 1; let _ = x; }\npub fn second() { let y = 2; let _ = y; }\n",
    );

    // Standalone Cargo package outside workspace members: must be excluded.
    dir.write(
        "other/Cargo.toml",
        "[package]\nname = \"other\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    dir.write(
        "other/src/lib.rs",
        "pub fn standalone() { let z = 3; let _ = z; }\n",
    );

    // Directory matching `crates/*` glob but also containing `vibe.toml`: must be excluded.
    dir.write(
        "crates/with-vibe/Cargo.toml",
        "[package]\nname = \"with-vibe\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    dir.write(
        "crates/with-vibe/vibe.toml",
        "[project]\nname = \"with-vibe\"\n",
    );
    dir.write(
        "crates/with-vibe/src/lib.rs",
        "pub fn vibe_sub() { let w = 4; let _ = w; }\n",
    );

    // Nested git worktree containing a symlink: must be skipped before symlink poisons `complete`.
    dir.write("wt/.git", "gitdir: /nonexistent/worktree\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path().join("Cargo.toml"), dir.path().join("wt/link"))
        .expect("create symlink inside nested worktree");

    let snap = vibe_workflow::slop::snapshot(dir.path(), ".", "").expect("workspace snapshot");

    let identical = snap
        .aggregates
        .iter()
        .find(|a| a.metric == "identical-functions")
        .expect("identical-functions row");
    assert_eq!(identical.reason, None, "complete inventory expected");
    assert_eq!(identical.measurement, Some(0));
    assert_eq!(identical.denominator, Some(2));

    let forwarding = snap
        .aggregates
        .iter()
        .find(|a| a.metric == "forwarding-functions")
        .expect("forwarding-functions row");
    assert_eq!(forwarding.measurement, Some(0));
    assert_eq!(forwarding.denominator, Some(2));
}

#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY"
)]
#[test]
fn spec_smells_handles_large_xml_linearly_and_finds_expected_hits() {
    let dir = TempDir::new("large-xml");
    let mut xml = String::with_capacity(260_000);
    xml.push_str("<spec>\n");
    for i in 0..1997 {
        let extra = if i == 0 { " note=\"a > b\"" } else { "" };
        xml.push_str(&format!(
            "  <fact id=\"F-{i:04}\" requires=\"implementation\"{extra}>Requirement number {i:04} defines deterministic handling for payload record alpha item {i:04}.</fact>\n"
        ));
    }
    // 1 unclassified live fact
    xml.push_str(
        "  <fact id=\"F-1997\">Requirement number 1997 defines deterministic handling without a classification attribute.</fact>\n",
    );
    // 1 implementation-leakage live fact
    xml.push_str(
        "  <fact id=\"F-1998\" requires=\"implementation\">Requirement number 1998 leaks internal path crate::engine::dispatch in prose.</fact>\n",
    );
    // 1 void fact with invalid requires
    xml.push_str(
        "  <fact id=\"F-1999\" status=\"v1/void\" requires=\"implementation\">Requirement number 1999 is retired yet still carries a requires attribute.</fact>\n",
    );
    xml.push_str("</spec>\n");
    assert!(
        xml.len() >= 200_000,
        "expected synthetic XML >= 200 KB, got {} bytes",
        xml.len()
    );

    dir.write("vibevm/vibespecs/common/PROP-001.xml", &xml);

    let started = Instant::now();
    let snap = vibe_workflow::slop::snapshot(dir.path(), ".", "").expect("large xml snapshot");
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(5),
        "large XML snapshot took {elapsed:?}, expected < 5s"
    );

    let find = |metric: &str| {
        snap.aggregates
            .iter()
            .find(|a| a.metric == metric)
            .unwrap_or_else(|| panic!("missing metric {metric}"))
    };

    let leakage = find("implementation-leakage");
    assert_eq!(leakage.measurement, Some(1));
    assert_eq!(leakage.denominator, Some(2000));

    let fluff = find("tautology-fluff");
    assert_eq!(fluff.measurement, Some(0));
    assert_eq!(fluff.denominator, Some(2000));

    let dup = find("norm-duplication");
    assert_eq!(dup.measurement, Some(0));
    assert_eq!(dup.denominator, Some(2000));

    let unclassified = find("unclassified");
    assert_eq!(unclassified.measurement, Some(1));
    assert_eq!(unclassified.denominator, Some(1999));

    let invalid_void = find("invalid-requires-on-void");
    assert_eq!(invalid_void.measurement, Some(1));
    assert_eq!(invalid_void.denominator, Some(1));

    let obesity_count = snap
        .aggregates
        .iter()
        .filter(|a| a.metric == "context-obesity")
        .count();
    assert_eq!(obesity_count, 2000);
}

#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY"
)]
#[test]
fn parallel_diagnose_slop_attach_produces_identical_sorted_output() {
    let dir = TempDir::new("parallel-diagnose");
    dir.write("README.md", "# Root consumer\n");

    for i in 0..8 {
        dir.write(
            &format!("dom-{i}/Cargo.toml"),
            &format!("[package]\nname = \"dom-{i}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        );
        dir.write(
            &format!("dom-{i}/src/lib.rs"),
            &format!(
                "pub fn work_{i}() {{ let v = {i}; let _ = v; }}\n#[test]\nfn check_{i}() {{ assert_eq!({i}, {i}); }}\n"
            ),
        );
    }

    let first = vibe_workflow::diagnose::diagnose(dir.path()).expect("diagnose run 0");
    assert_eq!(first.domains.len(), 9);
    let expected_order: Vec<String> = std::iter::once(".".to_owned())
        .chain((0..8).map(|i| format!("dom-{i}")))
        .collect();
    let actual_order: Vec<String> = first.domains.iter().map(|d| d.domain.clone()).collect();
    assert_eq!(actual_order, expected_order);
    for d in &first.domains {
        assert!(d.snapshot.is_some(), "missing snapshot for {}", d.domain);
    }

    let baseline = serde_json::to_string(&first).expect("serialize baseline");
    for run in 1..=4 {
        let diag = vibe_workflow::diagnose::diagnose(dir.path()).expect("diagnose repeat");
        let json = serde_json::to_string(&diag).expect("serialize repeat");
        assert_eq!(
            json, baseline,
            "run {run} diverged from baseline diagnose JSON"
        );
    }
}
