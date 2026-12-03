specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-ADOPT");

#[path = "vibesdd_package/projection.rs"]
mod projection;
#[path = "vibesdd_package/reduced.rs"]
mod reduced;
#[path = "vibesdd_package/support.rs"]
mod support;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use vibe_core::{Group, manifest::change::ClosureRecord};
use vibe_workspace::vibedeps::in_place_slot_abs_path;
use walkdir::WalkDir;

const ID: &str = "chg-22222222222222222222222222222222";
const WORK: &str = "schema=1\n[[items]]\nid=\"work-observe\"\n# Observed: retry issued two receipts.\n# Owner selection: no norm yet\n";

// Snapshot the entire specs tree outside changes, including title-only documents
// that have no requirements and would be invisible in a requirements query.
fn files_outside_changes(specs: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let changes = specs.join("changes");
    WalkDir::new(specs)
        .into_iter()
        .filter_entry(|e| e.path() != changes)
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(specs).unwrap().to_owned(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

fn check_instructions(skill: &str, track: &str) {
    for rule in [
        "suspected bugs as observations only",
        "Ask the domain owner which observations become contract",
        "author each selected fact with `vibe change op add --pin`",
        "With no selection record `no norm yet`, close the observation change and leave the baseline untouched",
        "Do not auto-promote",
    ] {
        assert!(skill.contains(rule), "missing: {rule}");
    }
    for rule in [
        "Track L is optional for large campaigns",
        "Only with multi-user-planning installed, keep the Process Neon plan in the current bound user-local steward/plan.toml",
        "Mode 1 audits observations and alternatives and freezes owner-selected contract",
        "Mode 2 derives normative specs, runs system skepticism, decomposes entries, reviews and revises them, then validates the plan before execution",
        "Plan nodes point outward to committed chg-* ids",
        "No committed change, work record or public note points back to a private path",
        "Without the flow, skip stewardship entirely: do not discover, read or create a private plan",
    ] {
        assert!(track.contains(rule), "missing: {rule}");
    }
    // Check both projected files for additional, unguarded private steps, not
    // just the existence of the guard or the absence of writes on disk.
    let allowed = [
        "ordinary adoption does not require the stewardship package.",
        "Only with multi-user-planning installed, keep the Process Neon plan in the current bound user-local steward/plan.toml.",
        "Mode 2 derives normative specs, runs system skepticism, decomposes entries, reviews and revises them, then validates the plan before execution.",
        "Plan nodes point outward to committed chg-* ids.",
        "No committed change, work record or public note points back to a private path.",
        "Without the flow, skip stewardship entirely: do not discover, read or create a private plan.",
    ];
    let mut remaining = format!("{skill}\n{track}");
    for phrase in allowed {
        remaining = remaining.replacen(phrase, "", 1);
    }
    let remaining = remaining.to_lowercase();
    for term in [
        "plan",
        "steward",
        "user-local",
        "private",
        ".vibe/",
        "vibe_settings",
    ] {
        assert!(!remaining.contains(term), "unexpected {term}: {remaining}");
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-ADOPT")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-DEPENDENCIES")]
fn vibesdd_project_adopt_contract() {
    drop(support::exercise_package());
    let reg = reduced::reduced_registry();
    let (_tmp, user, root, init) = support::init_package(reg.path());
    assert!(init.status.success(), "init: {init:?}");
    let group = Group::parse("org.vibevm.world").unwrap();
    assert!(
        !in_place_slot_abs_path(&root, &group, "multi-user-planning")
            .try_exists()
            .unwrap()
    );
    let steward = user.settings.join("steward");
    assert!(!steward.try_exists().unwrap());
    let (skill, track) = projection::project_skill(&root, &user, "vibesdd-adopt", "track-l.md");
    check_instructions(&skill, &track);

    let specs = root.join("vibevm/vibespecs");
    let report =
        |args: &[&str]| projection::json(user.vibe().current_dir(&root).arg("--json").args(args));
    let requirements = || {
        let r = report(&[
            "requirements",
            "--address-prefix",
            "spec://org.fixture/demo/",
        ]);
        assert_eq!(r["truncated"], false);
        r["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["address"].as_str().unwrap().to_owned())
            .collect::<BTreeSet<_>>()
    };
    let baseline = files_outside_changes(&specs);
    assert!(baseline.contains_key(Path::new("principles.xml")));
    let addresses = requirements();
    report(&[
        "change",
        "new",
        "--title",
        "Observe duplicate receipts",
        "--id",
        ID,
    ]);
    let change = specs.join("changes").join(ID);
    fs::write(
        change.join("intent.md"),
        "Record the existing retry behavior.\n",
    )
    .unwrap();
    fs::write(
        change.join("acceptance.md"),
        "Retain the observation without a baseline norm.\n",
    )
    .unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(change.join("change.toml"))
        .unwrap()
        .write_all(b"\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n")
        .unwrap();
    fs::write(change.join("work.toml"), WORK).unwrap();
    assert_eq!(report(&["change", "close", ID])["outcome"], "closed");
    let closure =
        ClosureRecord::parse_str(&fs::read_to_string(change.join("closure.toml")).unwrap())
            .unwrap();
    assert_eq!(closure.change, ID);
    assert!(closure.operations.is_empty());
    assert_eq!(fs::read_to_string(change.join("work.toml")).unwrap(), WORK);
    assert_eq!(files_outside_changes(&specs), baseline);
    assert_eq!(requirements(), addresses);
    for file in WalkDir::new(change)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
    {
        let record = fs::read_to_string(file.path()).unwrap().replace('\\', "/");
        let settings = user.settings.to_str().unwrap().replace('\\', "/");
        for path in [
            settings.as_str(),
            "steward/",
            "plan.toml",
            ".vibe/",
            "VIBE_SETTINGS",
        ] {
            assert!(!record.contains(path), "private path in {:?}", file.path());
        }
    }
    assert!(!steward.try_exists().unwrap());
}
