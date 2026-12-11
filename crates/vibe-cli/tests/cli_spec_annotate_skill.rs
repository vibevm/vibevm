//! Validate the authored flow and its consumer-visible, offline skill projection.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

const PACKAGE: &str = "org.vibevm.world/spec-annotate/v1.0.15";
const SKILL: &str = "vibe-annotate-specs";
const GUIDES: [&str; 4] = [
    "references/native-markdown.md",
    "references/openspec-2-2.md",
    "references/semantic-decomposition.md",
    "references/speckit-1-4.md",
];

fn registry() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap()
}

#[test]
fn package_passes_vibe_check() {
    let scratch = UserScratch::new();
    let result = scratch
        .vibe()
        .current_dir(registry().join(PACKAGE))
        .args(["--json", "check"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["command"], "check");
    assert_eq!(report["summary"]["error"], 0);
}

#[test]
fn offline_install_projects_skill_and_linked_guides() {
    let scratch = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        r#"[project]
group = "org.example"
name = "consumer"
version = "1.0.0"
[requires.packages]
"flow:org.vibevm.world/spec-annotate" = "=1.0.15"
"#,
    )
    .unwrap();
    let registry = registry();
    let result = scratch
        .vibe()
        .current_dir(project.path())
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(&registry)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");

    let projection = scratch
        .vibe()
        .current_dir(project.path())
        .args([
            "--offline",
            "skill",
            "install",
            "--agent",
            "codex",
            "--skill",
            SKILL,
            "--yes",
        ])
        .output()
        .unwrap();
    assert!(projection.status.success(), "{projection:?}");

    let source = registry.join(PACKAGE).join("skills").join(SKILL);
    let projected = project.path().join(".agents/skills").join(SKILL);
    for file in std::iter::once("SKILL.md").chain(GUIDES) {
        let read = |dir: &Path| {
            let path = dir.join(file);
            fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        };
        assert_eq!(read(&source), read(&projected), "projection of {file}");
    }

    // The entrypoint uses inline Markdown links to its bundled references.
    let skill = fs::read_to_string(projected.join("SKILL.md")).unwrap();
    let mut linked = BTreeSet::new();
    for tail in skill.split("](").skip(1) {
        let (target, _) = tail.split_once(')').expect("unterminated skill link");
        assert!(projected.join(target).is_file(), "broken link: {target}");
        linked.insert(target);
    }
    assert_eq!(linked, BTreeSet::from(GUIDES));
}
