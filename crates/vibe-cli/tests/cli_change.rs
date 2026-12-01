specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-COMMANDS");

use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_core::{Group, layout::current_specs_root, manifest::CURRENT_SCHEMA_VERSION};
use vibe_test_support::UserScratch;
use vibe_workspace::{
    Workspace,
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

fn fixture() -> (tempfile::TempDir, PathBuf) {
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
    (root, feature)
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}

fn change(
    user: &UserScratch,
    root: &Path,
    mode: &[&str],
    args: &[&str],
) -> assert_cmd::assert::Assert {
    user.vibe()
        .args(mode)
        .arg("change")
        .args(args)
        .arg("--path")
        .arg(root)
        .assert()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-COMMANDS")]
fn change_show_json_is_the_library_report() {
    let (root, _) = fixture();
    let selected = Workspace::discover_selected(root.path()).unwrap();
    let expected = vibe_requirements::change::change_report(&selected, ID).unwrap();
    let result = change(&UserScratch::new(), root.path(), &["--json"], &["show", ID]).success();
    let value: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(value, serde_json::to_value(expected).unwrap());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-COMMANDS")]
fn change_check_exits_one_on_stale_origin_and_zero_when_unavailable() {
    let (root, feature) = fixture();
    let user = UserScratch::new();
    let lock = root.path().join("vibe.lock");
    let bytes = fs::read(&lock).unwrap();
    fs::remove_file(&lock).unwrap();
    let result = change(&user, root.path(), &["--json"], &["check"]).code(0);
    let value: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(value["passed"], true);

    fs::write(lock, bytes).unwrap();
    fs::write(feature, format!("{FEAT} ")).unwrap();
    let result = change(&user, root.path(), &["--json"], &["check"]).code(1);
    let value: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(value["passed"], false);
    assert_eq!(
        value["changes"][0]["problems"][0],
        "origin feat:org.fixture/reusable-intent@=1.0.0 document spec://org.fixture/reusable-intent/FEAT-001#DELIVERY is stale"
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-COMMANDS")]
fn change_commands_leave_the_project_unchanged() {
    let (root, _) = fixture();
    let user = UserScratch::new();
    let before = snapshot(root.path());
    for args in [&["list"][..], &["show", ID], &["check", ID]] {
        change(&user, root.path(), &[], args).success();
        change(&user, root.path(), &["--json"], args).success();
    }
    assert_eq!(snapshot(root.path()), before);
}
