specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-PROTOCOL");

#[path = "vibesdd_package/support.rs"]
mod support;

use std::fs;
use vibe_core::Group;
use vibe_specdoc::{doc::Block, from_xml};
use vibe_wire::generated::requirements_report::RequirementsReport;
use vibe_workspace::vibedeps::slot_abs_path;

const PREFIX: &str = "spec://org.vibevm.world/vibesdd/flows/vibesdd/PROTOCOL#";
const RULES: &[(&str, &str)] = &[
    ("BASELINE", "Normative specs are the baseline."),
    (
        "CHANGE",
        "Write intent and acceptance before any operation. See \
        spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-DOCUMENT-ROLES.",
    ),
    (
        "PINS",
        "Pin each operation and fold it only against a fresh baseline. See \
        spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-FRESHNESS-GATE.",
    ),
    (
        "REVIEW",
        "Review and merge-target replay are read-only. See \
        spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-COMMAND and \
        spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY.",
    ),
    (
        "COVERAGE",
        "Report each expected address and its coverage state, never a verdict. See \
        spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR.",
    ),
    (
        "ZERO-BYPASS",
        "Use vibe change for edits to project baseline units; only a fold changes a spec:// unit.",
    ),
    (
        "ORDER",
        "Start with vibesdd-change, implement with vibesdd-build, then use vibesdd-review-fold. \
        Use vibesdd-inspect at any time and vibesdd-adopt once per brownfield project.",
    ),
    (
        "RESUME",
        "Read intent, acceptance, retained work and current diff. Run change check and process status with gates. \
        Reconcile code, tests and outstanding tasks; name and resume the next unfinished task even when every artifact exists. \
        See spec://org.vibevm.core/vibevm/common/PROP-084#ARTIFACT-STATES and \
        spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-GATES.",
    ),
    (
        "PROMOTE",
        "Observe behavior in change work first; only the domain owner selects what becomes contract. \
        Promote selections through pinned operations; no selection means no norm yet.",
    ),
];

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-PROTOCOL")]
fn installed_protocol_names_method() {
    let (_tmp, user, root) = support::exercise_package();
    let slot = slot_abs_path(
        &root,
        &Group::parse("org.vibevm.world").unwrap(),
        "vibesdd",
        &"1.0.14".parse().unwrap(),
    );
    let xml = fs::read_to_string(slot.join("vibevm/vibespecs/flows/vibesdd/PROTOCOL.xml")).unwrap();
    let doc = from_xml(&xml).unwrap();
    let method = doc
        .sections
        .iter()
        .find(|s| s.id.as_deref() == Some("METHOD"))
        .expect("METHOD section");

    let result = user
        .vibe()
        .current_dir(&root)
        .args(["--json", "requirements", "--address-prefix", PREFIX])
        .assert()
        .success();
    let report: RequirementsReport = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(report.rows.len(), RULES.len());
    for &(id, expected) in RULES {
        let address = format!("{PREFIX}{id}");
        assert!(
            report.rows.iter().any(|row| row.address == address),
            "missing {address}"
        );
        let text = method
            .blocks
            .iter()
            .find_map(|node| match &node.block {
                Block::Paragraph(unit) if unit.fact.as_ref()?.id.as_deref() == Some(id) => {
                    Some(&unit.text)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing METHOD fact {id}"));
        assert_eq!(
            text.split_whitespace().collect::<Vec<_>>().join(" "),
            expected,
            "{address}"
        );
    }
}
