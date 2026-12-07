specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use vibe_safefs::Project;
use vibe_workflow::{
    diagnose::{diagnose_domain, diagnose_held, diagnose_held_domain},
    error::WorkflowErrorCode,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("vibe-workflow-{tag}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, rel: &str, body: &str) {
        let full = self.0.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(full, body).expect("write fixture file");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn build_hybrid_fixture(tag: &str) -> TempDir {
    let dir = TempDir::new(tag);
    dir.write("README.md", "# Root Consumer\n");
    dir.write("src/lib.rs", "pub fn root_val() -> u32 { 1 }\n");
    dir.write(
        "child/Cargo.toml",
        "[package]\nname = \"child\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    dir.write("child/src/lib.rs", "pub fn child_val() -> u32 { 2 }\n");
    dir.write(
        "external/openspec/specs/sample.md",
        "# Sample Capability\n\n## Requirement: Example\nThe system shall work.\n",
    );
    dir
}

#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
#[test]
fn diagnose_held_domain_dot_returns_only_root_matching_full_diagnose_root_row() {
    let dir = build_hybrid_fixture("dot-scope");
    let project = Project::open(dir.path()).expect("open project");

    let full = diagnose_held(&project).expect("full diagnose_held");
    assert!(full.mixed, "hybrid fixture must be mixed in full diagnosis");
    assert!(full.domains.len() >= 3);
    let full_root = full
        .domains
        .iter()
        .find(|row| row.domain == ".")
        .expect("root domain row present");

    let scoped = diagnose_held_domain(&project, Some(".")).expect("scoped root diagnosis");
    assert!(!scoped.mixed);
    assert_eq!(scoped.domains.len(), 1);
    let row = &scoped.domains[0];
    assert_eq!(row.domain, ".");
    assert_eq!(row.level, full_root.level);
    assert_eq!(row.witnesses, full_root.witnesses);
    assert_eq!(row.routes, full_root.routes);
    assert!(row.snapshot.is_some());
    assert_eq!(
        serde_json::to_value(&row.snapshot).expect("serialize scoped snapshot"),
        serde_json::to_value(&full_root.snapshot).expect("serialize full snapshot"),
    );

    let via_path = diagnose_domain(dir.path(), Some(".")).expect("diagnose_domain root");
    assert!(!via_path.mixed);
    assert_eq!(via_path.domains.len(), 1);
    assert_eq!(via_path.domains[0].domain, ".");
    assert_eq!(via_path.domains[0].level, full_root.level);
}

#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]
#[test]
fn diagnose_held_domain_nested_selects_child_and_rejects_escapes_and_missing() {
    let dir = build_hybrid_fixture("nested-scope");
    dir.write(".claude/settings.json", "{}\n");
    dir.write("generated/out.txt", "gen\n");
    dir.write("regular.txt", "plain file\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path().join("external"), dir.path().join("linked"))
        .expect("create symlink");

    let project = Project::open(dir.path()).expect("open project");

    let external = diagnose_held_domain(&project, Some("external")).expect("diagnose external");
    assert!(!external.mixed);
    assert_eq!(external.domains.len(), 1);
    assert_eq!(external.domains[0].domain, "external");
    assert_eq!(external.domains[0].level, "L4a");

    let non_boundary = diagnose_held_domain(&project, Some("src")).expect("diagnose non-boundary");
    assert!(!non_boundary.mixed);
    assert_eq!(non_boundary.domains.len(), 1);
    assert_eq!(non_boundary.domains[0].domain, "src");

    for bad in ["../escape", "/etc", "external/", "", ".claude", "generated"] {
        assert_eq!(
            diagnose_held_domain(&project, Some(bad)).expect_err(bad),
            WorkflowErrorCode::UnsafePath,
            "expected UnsafePath for {bad:?}"
        );
    }

    #[cfg(unix)]
    assert_eq!(
        diagnose_held_domain(&project, Some("linked")).expect_err("symlink dir"),
        WorkflowErrorCode::UnsafePath
    );

    for missing in ["does-not-exist", "does-not-exist/nested", "regular.txt"] {
        assert_eq!(
            diagnose_held_domain(&project, Some(missing)).expect_err(missing),
            WorkflowErrorCode::PrerequisiteMissing,
            "expected PrerequisiteMissing for {missing:?}"
        );
    }
}
