//! Validate the authored flow and its consumer-visible, offline skill projection.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

const PACKAGE: &str = "org.vibevm.world/spec-annotate/v1.0.16";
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

/// Copy the first Markdown fence after the guide's After label verbatim, including
/// any shorter code fences nested inside it.
fn after_example(guide: &str) -> String {
    let source = fs::read_to_string(
        registry()
            .join(PACKAGE)
            .join("skills")
            .join(SKILL)
            .join("references")
            .join(guide),
    )
    .unwrap();
    let (_, after) = source
        .split_once("**After**")
        .unwrap_or_else(|| panic!("{guide}: missing After example"));
    let mut lines = after.lines().skip(1).skip_while(|line| line.is_empty());
    let fence = lines
        .next()
        .and_then(|line| line.strip_suffix("md"))
        .filter(|f| f.len() >= 3 && f.bytes().all(|b| b == b'`'))
        .unwrap_or_else(|| panic!("{guide}: expected Markdown fence"));
    let mut example = String::new();
    for line in lines {
        if line == fence {
            return example;
        }
        example.push_str(line);
        example.push('\n');
    }
    panic!("{guide}: unterminated After example");
}

#[test]
fn guide_after_examples_pass_real_parsers_with_zero_diagnostics() {
    let native = vibe_specdoc::from_markdown(&after_example("native-markdown.md"))
        .expect("native-markdown.md: invalid After example");
    let facts: BTreeSet<_> = native
        .sections
        .iter()
        .flat_map(|s| &s.blocks)
        .filter_map(|node| match &node.block {
            vibe_specdoc::doc::Block::Paragraph(unit) => unit.fact.as_ref()?.id.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(
        facts,
        BTreeSet::from(["SESSION-IDLE-TIMEOUT", "SESSION-POLL-EXCLUSION"])
    );

    let mut openspec = after_example("openspec-2-2.md");
    if openspec.starts_with("## Purpose") {
        openspec.insert_str(0, "# Sessions\n\n");
    }
    let speckit = format!(
        "# Feature Specification: Sessions\n\n## User Scenarios & Testing\n\n{}",
        after_example("speckit-1-4.md")
    );
    for (dialect, edition, path, source, expected) in [
        (
            "openspec",
            "2.2",
            "specs/sessions/spec.md",
            openspec,
            [
                "SESSION-IDLE-TIMEOUT",
                "SESSION-POLL-EXCLUSION",
                "SESSION-CLOCK",
            ],
        ),
        (
            "speckit",
            "1.4",
            "specs/001-sessions/spec.md",
            speckit,
            [
                "SESSION-EXPIRED-STATUS",
                "SESSION-EXPIRED-BODY",
                "SESSION-CLOCK",
            ],
        ),
    ] {
        let lowered =
            vibe_dialect::recipe(dialect, edition)
                .unwrap()
                .lower(&vibe_dialect::SourceTree {
                    files: vec![vibe_dialect::SourceFile {
                        path: path.into(),
                        bytes: source.into_bytes(),
                    }],
                });
        assert!(
            lowered.diagnostics.is_empty(),
            "{dialect}: {:?}",
            lowered.diagnostics
        );
        let [doc] = lowered.documents.as_slice() else {
            panic!("{dialect}: expected one lowered document")
        };
        let facts: BTreeSet<_> = doc.fact_origins.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(facts, BTreeSet::from(expected), "{dialect}");
    }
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
"flow:org.vibevm.world/spec-annotate" = "=1.0.16"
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
