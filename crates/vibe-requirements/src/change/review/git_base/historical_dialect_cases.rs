specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE");

use super::{GitBases, find_section, section_xml, unit_digest};
use crate::change::{
    OperationOutcome,
    dialect_change_cases::{MANIFEST, SESSION, SHORTEN, write},
    plan_dialect_fold, read_dialect_changes,
};
use std::{fs, path::Path, process::Command};
use vibe_workspace::Workspace;

const AUTHORED: &str = "openspec/specs/session/spec.md";
const DELTA: &str = "openspec/changes/shorten/specs/session/spec.md";
const MIRROR: &str = "vibevm/vibespecs/openspec/session.xml";
const ARCHIVE: &str = "openspec/changes/archive/retire/specs/session/spec.md";
const DOC: &str = "openspec/session";

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn snapshot(repo: &Path) -> GitBases {
    git(repo, &["add", "."]);
    git(
        repo,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "snapshot",
        ],
    );
    GitBases::capture(repo, None)
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE")]
fn dialect_base_requires_historical_authored_inputs() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path();
    let root = repo.join("ws/member");
    let id = "Idle_timeout";
    write(
        repo,
        "ws/vibe.toml",
        "[project]\nname='workspace'\nversion='1.0.0'\n[workspace]\nmembers=['member']\n",
    );
    write(&root, "vibe.toml", MANIFEST);
    write(&root, AUTHORED, SESSION);
    write(&root, DELTA, SHORTEN);
    write(
        &root,
        ARCHIVE,
        "## REMOVED Requirements\n\n### Requirement: Legacy timeout\n**Reason**: Replaced.\n",
    );
    let selected = Workspace::discover_selected(&root).unwrap();
    let read = read_dialect_changes(&selected).unwrap();
    let change = read.changes.iter().find(|c| c.id == "shorten").unwrap();
    let source = read.source_of(change).unwrap();
    let doc = &read.documents.get(DOC).unwrap().doc;
    let old = find_section(&doc.sections, id).unwrap();
    let pin = unit_digest(old);
    let tombstone = find_section(&doc.sections, "Legacy_timeout").unwrap();
    let lookup =
        |bases: &GitBases, id: &str, pin: &str| bases.dialect(source, "ws", "member", DOC, id, pin);
    git(repo, &["init", "-q"]);
    write(&root, MIRROR, &vibe_specdoc::to_xml(doc));
    fs::remove_file(root.join(AUTHORED)).unwrap();
    let mirror_only = snapshot(repo);
    write(&root, AUTHORED, SESSION);
    let original = snapshot(repo);
    write(
        &root,
        AUTHORED,
        &SESSION.replace("15 minutes", "20 minutes"),
    );
    let edited = snapshot(repo);
    write(
        &root,
        AUTHORED,
        &SESSION.replace("15 minutes", "30 minutes"),
    );
    assert_eq!(lookup(&edited, id, &pin), Some(section_xml(old)));
    assert_eq!(lookup(&mirror_only, id, &pin), None);
    assert_eq!(
        lookup(&original, id, &format!("sha256:{}", "0".repeat(64))),
        None
    );
    assert_eq!(lookup(&original, "Different_id", &pin), None);
    assert_eq!(
        lookup(&original, "Legacy_timeout", &unit_digest(tombstone)),
        Some(section_xml(tombstone))
    );

    // Return to the original authored blob without the input that supplied its tombstone.
    write(&root, AUTHORED, SESSION);
    fs::remove_file(root.join(ARCHIVE)).unwrap();
    let incomplete = snapshot(repo);
    // The intervening 20-minute blob still had the companion; use the Requirements parent
    // digest, which depends on both the original prose and the archived tombstone.
    let parent = find_section(&doc.sections, "Requirements").unwrap();
    assert_eq!(
        lookup(&original, "Requirements", &unit_digest(parent)),
        Some(section_xml(parent))
    );
    assert_eq!(
        lookup(&incomplete, "Requirements", &unit_digest(parent)),
        None
    );
    write(&root, "vibe.toml", &MANIFEST.replace("2.2", "2.1"));
    assert_eq!(lookup(&snapshot(repo), id, &pin), None);
    // No earlier copy of this new authored blob can satisfy either lookup.
    write(&root, "vibe.toml", MANIFEST);
    write(
        &root,
        AUTHORED,
        &SESSION.replace("Requirement: Idle timeout", "Requirement: Different id"),
    );
    let other = snapshot(repo);
    let wrong = read_dialect_changes(&selected).unwrap();
    let renamed = find_section(
        &wrong.documents.get(DOC).unwrap().doc.sections,
        "Different_id",
    )
    .unwrap();
    assert_eq!(lookup(&other, id, &unit_digest(renamed)), None);
    assert_eq!(
        lookup(&other, "Different_id", &unit_digest(renamed)),
        Some(section_xml(renamed))
    );
    // A surviving section from a partial lowering is not a verified historical base.
    let invalid = SESSION.replace("Idle timeout", "Partial timeout");
    write(
        &root,
        AUTHORED,
        &format!("{invalid}\n### Requirement: Partial timeout\n\nDuplicate.\n"),
    );
    let partial = read_dialect_changes(&selected).unwrap();
    let section = find_section(
        &partial.documents.get(DOC).unwrap().doc.sections,
        "Partial_timeout",
    )
    .unwrap();
    assert_eq!(
        lookup(&snapshot(repo), "Partial_timeout", &unit_digest(section)),
        None
    );
    // Lookup neither mutates nor refuses the fold of the held change.
    let fold = plan_dialect_fold(&read, change, true, "2026-12-03").unwrap();
    assert_eq!(
        fold.evaluation.plan.operations[0].outcome,
        OperationOutcome::Apply
    );
}
