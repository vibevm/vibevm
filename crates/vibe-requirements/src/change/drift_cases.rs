use super::{CaptureStatus, change_report, check_changes};
use std::{fs, path::PathBuf};
use vibe_core::{Group, layout::current_specs_root, manifest::CURRENT_SCHEMA_VERSION};
use vibe_workspace::{
    SelectedWorkspace, Workspace,
    vibedeps::{sha256_bytes, slot_abs_path},
};

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
const WORK: &str = "schema=1\n[[items]]\nid='work-a'\ntouches=['src/a.rs']\n[[items]]\nid='work-b'\npredecessors=['work-a']\nneeds=[{kind='verification',target='tests/a.rs'}]\n[[items]]\nid='work-c'\ntouches=['src/c.rs']\n";
const SLOT_MANIFEST: &str =
    "[package]\nkind='feat'\ngroup='org.fixture'\nname='reusable-intent'\nversion='1.0.0'\n";
const FEAT: &str = "# Feature\n\n##DELIVERY Deliver it.\n";

fn fixture() -> (tempfile::TempDir, SelectedWorkspace, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
    )
    .unwrap();
    let slot = slot_abs_path(
        root.path(),
        &Group::parse("org.fixture").unwrap(),
        "reusable-intent",
        &"1.0.0".parse().unwrap(),
    );
    let specs = slot.join(current_specs_root());
    fs::create_dir_all(&specs).unwrap();
    let feature = specs.join("FEAT-001.md");
    fs::write(&feature, FEAT).unwrap();
    fs::write(slot.join("vibe.toml"), SLOT_MANIFEST).unwrap();
    fs::write(root.path().join("vibe.lock"), format!(
        "[meta]\ngenerated_by = \"fixture\"\ngenerated_at = \"2026-01-01T00:00:00Z\"\nschema_version = {CURRENT_SCHEMA_VERSION}\n\n\
         [[package]]\nkind = \"feat\"\nname = \"reusable-intent\"\ngroup = \"org.fixture\"\nversion = \"1.0.0\"\n\
         source_url = \"https://example.invalid/reusable-intent.git\"\ncontent_hash = \"sha256:{}\"\nmaterialization = \"copy\"\n", "a".repeat(64)
    )).unwrap();
    let dir = root
        .path()
        .join(current_specs_root())
        .join("changes")
        .join(ID);
    fs::create_dir_all(&dir).unwrap();
    let text = TEXT
        .replace(&"a".repeat(64), &sha256_bytes(SLOT_MANIFEST.as_bytes()))
        .replace(&"b".repeat(64), &sha256_bytes(FEAT.as_bytes()));
    fs::write(
        dir.join("change.toml"),
        format!(
            "{text}\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n"
        ),
    )
    .unwrap();
    fs::write(
        dir.join("intent.md"),
        "# Intent\n@fact:INTENT Shared intent.\n",
    )
    .unwrap();
    fs::write(
        dir.join("acceptance.md"),
        "# Acceptance\n@fact:ACCEPT Local criterion.\n",
    )
    .unwrap();
    fs::write(dir.join("work.toml"), WORK).unwrap();
    let selected = Workspace::discover_selected(root.path()).unwrap();
    (root, selected, feature)
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE")]
fn origin_captures_match_installed_bytes() {
    let (_root, sel, _) = fixture();
    let report = change_report(&sel, ID).unwrap();
    let [origin] = report.origins.as_slice() else {
        panic!("expected one origin")
    };
    let [doc] = origin.documents.as_slice() else {
        panic!("expected one citation")
    };
    assert_eq!(origin.locked_version.as_deref(), Some("1.0.0"));
    assert_eq!(origin.manifest.status, CaptureStatus::Matched);
    assert_eq!(
        origin.manifest.actual.as_ref(),
        Some(&origin.manifest.declared)
    );
    assert_eq!(doc.status, CaptureStatus::Matched);
    assert_eq!(doc.actual.as_ref(), Some(&doc.declared));
    let check = check_changes(&sel, &[]).unwrap();
    assert_eq!(check.protocol, "vibe-change-check/1");
    assert!(check.passed);
    assert_eq!(check.changes.len(), 1);
    assert_eq!(check.changes[0].id, ID);
    assert!(check.changes[0].passed);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE")]
fn edited_origin_document_is_stale_and_fails_check() {
    let (_root, sel, feature) = fixture();
    fs::write(feature, format!("{FEAT} ")).unwrap();
    let origin = &change_report(&sel, ID).unwrap().origins[0];
    assert_eq!(origin.manifest.status, CaptureStatus::Matched);
    assert_eq!(origin.documents[0].status, CaptureStatus::Stale);
    let check = check_changes(&sel, &[ID.into()]).unwrap();
    assert!(!check.passed);
    assert!(!check.changes[0].passed);
    assert_eq!(
        check.changes[0].problems,
        [
            "origin feat:org.fixture/reusable-intent@=1.0.0 document spec://org.fixture/reusable-intent/FEAT-001#DELIVERY is stale"
        ]
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE")]
fn missing_origin_document_is_missing() {
    let (_root, sel, feature) = fixture();
    fs::remove_file(feature).unwrap();
    let origin = &change_report(&sel, ID).unwrap().origins[0];
    assert_eq!(origin.manifest.status, CaptureStatus::Matched);
    assert_eq!(origin.documents[0].status, CaptureStatus::Missing);
    assert_eq!(origin.documents[0].actual, None);
    let check = check_changes(&sel, &[ID.into()]).unwrap();
    assert!(!check.passed);
    assert_eq!(
        check.changes[0].problems,
        [
            "origin feat:org.fixture/reusable-intent@=1.0.0 document spec://org.fixture/reusable-intent/FEAT-001#DELIVERY is missing"
        ]
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE")]
fn unlocked_origin_is_unavailable_and_passes_check() {
    let (root, sel, _) = fixture();
    fs::remove_file(root.path().join("vibe.lock")).unwrap();
    let origin = &change_report(&sel, ID).unwrap().origins[0];
    assert_eq!(origin.locked_version, None);
    assert_eq!(origin.manifest.status, CaptureStatus::Unavailable);
    assert_eq!(origin.manifest.actual, None);
    assert_eq!(origin.documents[0].status, CaptureStatus::Unavailable);
    assert_eq!(origin.documents[0].actual, None);
    assert!(check_changes(&sel, &[]).unwrap().passed);
}
