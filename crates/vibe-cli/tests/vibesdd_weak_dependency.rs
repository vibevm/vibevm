specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-DEPENDENCIES");

#[path = "vibesdd_package/reduced.rs"]
mod reduced;
#[allow(dead_code)] // Only the package initializer and registry are shared here.
#[path = "vibesdd_package/support.rs"]
mod support;

use std::fs;
use vibe_core::{Group, layout::current_specs_root, manifest::Lockfile};
use vibe_workspace::vibedeps::{in_place_slot_abs_path, slot_abs_path};

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-DEPENDENCIES")]
fn missing_planning_flow_warns_and_skips() {
    let reg = reduced::reduced_registry();
    let (_tmp, user, root, init) = support::init_package(reg.path());
    assert!(init.status.success(), "init: {init:?}");

    let diagnostics = String::from_utf8(init.stderr).unwrap();
    let warnings: Vec<_> = diagnostics
        .lines()
        .filter(|l| l.contains("not installed"))
        .collect();
    assert_eq!(warnings.len(), 1, "{diagnostics}");
    let (recommendation, reason) = warnings[0].rsplit_once(" · ").expect("missing skip reason");
    assert!(recommendation.contains("org.vibevm.world/multi-user-planning not installed · recommended by org.vibevm.world/vibesdd"), "{diagnostics}");
    assert!(!reason.trim().is_empty(), "{diagnostics}");

    let group = Group::parse("org.vibevm.world").unwrap();
    let lock = Lockfile::read(root.join(Lockfile::FILENAME)).unwrap();
    assert_eq!(lock.packages.len(), reduced::PACKAGES.len());
    for (name, version) in reduced::PACKAGES {
        let pin = version.parse().unwrap();
        assert!(
            lock.packages
                .iter()
                .any(|row| row.group == group && row.name.as_str() == name && row.version == pin),
            "missing pin {name}@{version}"
        );
        let slot = slot_abs_path(&root, &group, name, &pin);
        assert!(slot.join("vibe.toml").is_file(), "missing slot {slot:?}");
    }
    assert!(
        !in_place_slot_abs_path(&root, &group, "multi-user-planning")
            .try_exists()
            .unwrap()
    );

    const ID: &str = "chg-33333333333333333333333333333333";
    let new = user
        .vibe()
        .current_dir(&root)
        .args(["change", "new", "--title", "First", "--id", ID])
        .output()
        .unwrap();
    assert!(new.status.success(), "change new: {new:?}");
    let path = root
        .join(current_specs_root())
        .join("changes")
        .join(ID)
        .join("change.toml");
    let change: toml::Table = toml::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(change["change"]["id"].as_str(), Some(ID));
    assert_eq!(change["change"]["title"].as_str(), Some("First"));
    assert!(change["origins"].as_array().unwrap().is_empty());
}
