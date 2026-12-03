specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-AUTHORING-GUIDE");

#[path = "vibesdd_package/support.rs"]
mod support;

use std::fs;
use vibe_core::Group;
use vibe_specdoc::{doc::Block, from_xml};
use vibe_wire::generated::requirements_report::RequirementsReport;
use vibe_workspace::vibedeps::slot_abs_path;

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-AUTHORING-GUIDE"
)]
fn installed_guide_is_non_normative() {
    let (_tmp, user, root) = support::exercise_package();
    let slot = slot_abs_path(
        &root,
        &Group::parse("org.vibevm.world").unwrap(),
        "vibesdd",
        &"1.0.14".parse().unwrap(),
    );
    let xml = fs::read_to_string(slot.join("vibevm/vibespecs/flows/vibesdd/AUTHORING-GUIDE.xml"))
        .expect("installed guide");
    let doc = from_xml(&xml).unwrap();
    assert!(doc.status.is_none() && doc.preamble.is_empty());
    let [author] = &doc.sections[..] else {
        panic!("expected one authoring section");
    };
    assert_eq!(author.id.as_deref(), Some("AUTHOR"));
    assert!(author.status.is_none() && author.sections.is_empty());
    let mut paragraphs = Vec::new();
    for node in &author.blocks {
        let Block::Paragraph(unit) = &node.block else {
            panic!("expected authoring prose");
        };
        assert!(unit.fact.is_none(), "guide contains a tagged fact");
        paragraphs.push(unit.text.as_str());
    }
    let prose = paragraphs.join("\n");
    for phrase in [
        "one exact rule and a stable id",
        "trigger, diagnostic and unchanged bytes",
        "package-root examples/sample.xml as examples only, never as the baseline",
        "Intent names the actor, problem and desired behavior",
        "Acceptance names the fixture, action, observable result and a refusal case",
        "Write both before any operation",
        "vibe spec new common/limits.xml --title Limits",
        "vibe spec fmt --check common/limits.xml",
        "vibe change op add",
        "--pin",
        "Preview the fold before applying",
    ] {
        assert!(prose.contains(phrase), "missing guide text: {phrase}");
    }

    let requirements = |prefix| {
        let result = user
            .vibe()
            .current_dir(&root)
            .args(["--json", "requirements", "--address-prefix", prefix])
            .assert()
            .success();
        let report: RequirementsReport =
            serde_json::from_slice(&result.get_output().stdout).unwrap();
        assert!(!report.truncated);
        report.rows
    };
    assert!(
        requirements("spec://org.vibevm.world/vibesdd/flows/vibesdd/AUTHORING-GUIDE#").is_empty()
    );
    let consumer = requirements("spec://org.fixture/demo/");
    assert!(
        consumer
            .iter()
            .any(|r| r.address == "spec://org.fixture/demo/principles#FIRST")
    );
    assert!(!consumer.iter().any(|r| r.address.ends_with("#SAMPLE-ONLY")));

    for args in [
        &["spec", "new", "common/limits.xml", "--title", "Limits"][..],
        &["spec", "fmt", "--check", "common/limits.xml"],
    ] {
        user.vibe().current_dir(&root).args(args).assert().success();
    }
}
