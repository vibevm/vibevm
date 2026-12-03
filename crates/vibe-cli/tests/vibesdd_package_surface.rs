specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILLS");

#[path = "vibesdd_package/projection.rs"]
mod projection;
#[path = "vibesdd_package/support.rs"]
mod support;

use serde_json::json;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use vibe_core::{Group, manifest::Manifest};
use vibe_specdoc::{
    commonmark::{CommonMarkDoc, NodeKind},
    doc::Block,
    from_xml,
};
use vibe_workspace::{tree::build_tree, vibedeps::slot_abs_path};
use walkdir::WalkDir;

const GUIDE: &str = "vibevm/vibespecs/flows/vibesdd/AUTHORING-GUIDE.xml";
const SKILLS: [(&str, &str, &str, &str); 5] = [
    (
        "vibesdd-change",
        "start.md",
        "hand off to build, not acceptance",
        "--pin",
    ),
    (
        "vibesdd-build",
        "evidence.md",
        "commands and observed results, not acceptance",
        "each expected address and its actual state",
    ),
    (
        "vibesdd-review-fold",
        "reconcile.md",
        "operation outcomes and remaining diagnostics",
        "apply and closure separately",
    ),
    (
        "vibesdd-inspect",
        "report.md",
        "Name every unavailable axis",
        "Report kernel words only",
    ),
    (
        "vibesdd-adopt",
        "track-l.md",
        "separate domain document with `vibe spec new`",
        "only a recorded domain-owner selection authorizes a fact",
    ),
];

fn assert_router(root: &Path, slot: &Path, manifest: &Manifest) {
    let xml =
        fs::read_to_string(slot.join(&manifest.boot_snippet.as_ref().unwrap().source)).unwrap();
    let router = from_xml(&xml).unwrap();
    let paragraphs: Vec<_> = router
        .preamble
        .iter()
        .map(|node| match &node.block {
            Block::Paragraph(unit) => unit.text.as_str(),
            _ => panic!("expected a router paragraph"),
        })
        .collect();
    let [axes, rule, destinations] = paragraphs.as_slice() else {
        panic!("expected axes, rule and destinations")
    };
    for sentence in [
        "Normative specs are baseline.",
        "Intent and acceptance precede ops.",
        "Pin ops; never fold stale.",
        "Review and replay are read-only.",
        "Coverage names expected address and state, no verdict.",
    ] {
        assert!(axes.contains(sentence), "missing axis: {sentence}");
    }
    assert_eq!(
        *rule,
        "Edit spec:// baseline only via vibe change and fold."
    );
    let parts: Vec<_> = destinations.trim_end_matches('.').split("; ").collect();
    let [guide, skills, tools] = parts.as_slice() else {
        panic!("expected guide, skills and tools")
    };
    assert_eq!(*guide, GUIDE);
    let xml = fs::read_to_string(slot.join(guide)).unwrap();
    let guide = from_xml(&xml).unwrap();
    assert_eq!(guide.title.unwrap().text, "VibeSDD authoring guide");
    assert!(guide.sections.iter().flat_map(|s| &s.blocks).any(|node| matches!(
        &node.block, Block::Paragraph(unit) if unit.text.contains("separate domain document with vibe spec new")
    )));
    assert!(
        skills
            .split_whitespace()
            .eq(manifest.skills.iter().map(|row| row.name.as_str()))
    );
    assert!(tools.split_whitespace().eq([
        "change_review",
        "coverage_query",
        "process_status",
        "where_context"
    ]));

    let index = build_tree(root).unwrap().boot.index_md;
    assert!(
        index
            .static_pointer
            .into_iter()
            .chain(
                index
                    .entries
                    .into_iter()
                    .filter(|e| e.when.is_none())
                    .map(|e| e.path)
            )
            .any(|path| fs::read_to_string(root.join(path))
                .unwrap()
                .contains("Pin ops; never fold stale.")),
        "router missing from generated boot"
    );
}

fn check_links(dir: &Path, file: &Path, text: &str, required: Option<&Path>) {
    let references = dir.join("references").canonicalize().unwrap();
    let mut found = required.is_none();
    for node in CommonMarkDoc::parse(text).nodes() {
        if let NodeKind::Link { destination, .. } | NodeKind::Image { destination, .. } = &node.kind
        {
            let path = destination.split('#').next().unwrap();
            if path.is_empty() || path.contains("://") {
                continue;
            }
            assert!(Path::new(path).is_relative(), "{destination}");
            found |=
                matches!(&node.kind, NodeKind::Link { .. }) && required == Some(Path::new(path));
            let target = dir
                .join(file.parent().unwrap())
                .join(path)
                .canonicalize()
                .unwrap();
            assert!(
                target.starts_with(&references) && target.is_file(),
                "{destination}"
            );
        }
    }
    assert!(found, "missing recipe link: {required:?}");
}

fn check_report(text: &str, boundary: &str) {
    let lower = text.to_lowercase();
    assert!(
        lower.contains(&boundary.to_lowercase()),
        "missing {boundary}"
    );
    for clause in lower.split(['.', ';', '!', '?', '\n']) {
        for phrase in ["ready to merge", "change verified", "change accepted"] {
            for (at, _) in clause.match_indices(phrase) {
                let prefix = clause[..at].rsplit([',', ':']).next().unwrap();
                assert!(
                    prefix
                        .split_whitespace()
                        .any(|w| matches!(w, "never" | "not" | "no" | "without")),
                    "verdict: {clause}"
                );
            }
        }
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILLS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOT-SNIPPET")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-NO-DUPLICATION")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-NO-VERDICT")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP")]
fn installed_router_is_closed() {
    let (_tmp, user, root) = support::exercise_package();
    let slot = slot_abs_path(
        &root,
        &Group::parse("org.vibevm.world").unwrap(),
        "vibesdd",
        &"1.0.14".parse().unwrap(),
    );
    let manifest = Manifest::read(slot.join("vibe.toml")).unwrap();
    assert_router(&root, &slot, &manifest);
    let authored = support::registry().join("org.vibevm.world/vibesdd/v1.0.14");
    let raw: toml::Table = fs::read_to_string(authored.join("vibe.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        raw.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        BTreeSet::from([
            "package",
            "compatibility",
            "requires",
            "recommends",
            "boot_snippet",
            "bootstrap",
            "process",
            "skill"
        ])
    );
    let mut expected = BTreeSet::from(
        [
            "vibe.toml",
            "bootstrap/principles.xml",
            "examples/sample.xml",
            "vibevm/vibespecs/boot/00-flow-vibesdd.xml",
            "vibevm/vibespecs/processes/vibesdd.toml",
            "vibevm/vibespecs/flows/vibesdd/PROTOCOL.xml",
            GUIDE,
        ]
        .map(PathBuf::from),
    );
    assert_eq!(manifest.skills.len(), SKILLS.len());
    for (row, (name, reference, body_rule, recipe_rule)) in manifest.skills.iter().zip(SKILLS) {
        assert_eq!(row.name, name);
        let (skill, recipe) = projection::project_skill(&root, &user, name, reference);
        let normalized = skill.replace("\r\n", "\n");
        let (header, body) = normalized
            .strip_prefix("---\n")
            .unwrap()
            .split_once("\n---\n")
            .unwrap();
        assert!(
            header
                .lines()
                .filter_map(|line| line.strip_prefix("name: "))
                .eq([name])
        );
        let target = Path::new("references").join(reference);
        let projected = root.join(".claude/skills").join(name);
        let skill_file = Path::new("SKILL.md");
        expected.extend([row.path.join(skill_file), row.path.join(&target)]);
        check_links(&projected, skill_file, body, Some(&target));
        check_links(&projected, &target, &recipe, None);
        check_report(body, body_rule);
        check_report(&recipe, recipe_rule);
        if name == "vibesdd-adopt" {
            assert!(
                body.contains("vibe change op add --pin") && recipe.contains("pinned operation")
            );
        }
    }
    let files: BTreeSet<_> = WalkDir::new(&authored)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| !e.file_type().is_dir())
        .map(|e| {
            assert!(e.file_type().is_file(), "unexpected entry: {e:?}");
            e.path().strip_prefix(&authored).unwrap().to_owned()
        })
        .collect();
    assert_eq!(files, expected);

    let scratch = tempfile::tempdir().unwrap();
    let copy = scratch.path().join("package");
    vibe_doc::examples::sandbox::copy_tree(&authored, &copy).unwrap();
    fs::remove_file(copy.join("vibevm/vibespecs/skills/vibesdd-build/references/evidence.md"))
        .unwrap();
    let report = projection::json(
        user.vibe()
            .current_dir(scratch.path())
            .args([
                "--json",
                "skill",
                "install",
                "--agent",
                "claude",
                "--scope",
                "project",
                "--dry-run",
                "--skill",
                "vibesdd-build",
                "--path",
            ])
            .arg(copy),
    );
    assert_eq!(
        report["unresolved_references"],
        json!([{"skill":"vibesdd-build", "file":"SKILL.md", "reference":"references/evidence.md"}])
    );
}
