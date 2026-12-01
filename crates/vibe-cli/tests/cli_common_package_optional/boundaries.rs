//! Unconnected incoming/removal operations refuse without disturbing accepted state.
use super::*;

fn add_root(fixture: &Fixture, name: &str, optional: Option<bool>) {
    let path = fixture.project.join("vibe.toml");
    let mut manifest = Manifest::read(&path).unwrap();
    manifest
        .requires
        .packages
        .push(vibe_core::PackageRef::parse(&format!("{GROUP}/{name}@^1")).unwrap());
    if let Some(optional) = optional {
        manifest
            .requires
            .optional
            .insert(coordinate(name), optional);
    }
    manifest.write(path).unwrap();
}
fn uninstall(fixture: &Fixture, name: &str) -> Output {
    fixture
        .user
        .vibe()
        .current_dir(&fixture.project)
        .env("HOME", fixture.root.join("home"))
        .env("USERPROFILE", fixture.root.join("home"))
        .env_remove("VIBE_AGENT_COMMAND")
        .env_remove("VIBE_AGENT_ARGS")
        .env_remove("VIBE_INVOKED_BY")
        .args([
            "uninstall",
            &coordinate(name),
            "--path",
            fixture.project.to_str().unwrap(),
            "--assume-yes",
            "--json",
        ])
        .output()
        .unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-069#CONSUMER-MERGE")]
fn bare_package_edge_cannot_disappear_behind_workspace_configuration() {
    let fixture = Fixture::new(true);
    fixture.install_ok();
    let parent = "oracle-parent";
    leaf(&fixture.registry, parent, "PARENT_MARKER");
    let path = fixture
        .registry
        .join(GROUP)
        .join(parent)
        .join("v1.0.0/vibe.toml");
    let mut manifest = Manifest::read(&path).unwrap();
    manifest
        .requires
        .packages
        .push(vibe_core::PackageRef::parse(&format!("{GROUP}/{DRIVER}@^1")).unwrap());
    manifest.write(path).unwrap();
    add_root(&fixture, parent, None);
    let lock = fs::read(fixture.project.join("vibe.lock")).unwrap();
    let authored = fs::read(fixture.project.join("vibe.toml")).unwrap();
    let boot = fixture.static_boot();
    let hooks = fixture.hooks();
    let output = fixture.install();
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.status.success(), "{diagnostic}");
    assert!(
        diagnostic.contains("candidate-conditioned")
            && diagnostic.contains(parent)
            && diagnostic.contains(DRIVER),
        "{diagnostic}"
    );
    assert_eq!(fs::read(fixture.project.join("vibe.lock")).unwrap(), lock);
    assert_eq!(
        fs::read(fixture.project.join("vibe.toml")).unwrap(),
        authored
    );
    assert_eq!(fixture.static_boot(), boot);
    assert_eq!(fixture.hooks(), hooks);
    assert!(!fixture.slot(parent).exists());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-069#PACKAGE-ADMISSION")]
fn configured_uninstall_unrelated_root_preserves_owner_record() {
    let fixture = Fixture::new(true);
    let unrelated = "oracle-unrelated";
    leaf(&fixture.registry, unrelated, "UNRELATED_MARKER");
    add_root(&fixture, unrelated, Some(false));
    fixture.install_ok();
    let configuration = fixture.lock().configurations;
    let hooks = fixture.hooks();
    let output = uninstall(&fixture, unrelated);
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!fixture.slot(unrelated).exists());
    assert_eq!(fixture.lock().configurations, configuration);
    assert!(
        !Manifest::read(fixture.project.join("vibe.toml"))
            .unwrap()
            .requires
            .optional
            .contains_key(&coordinate(unrelated))
    );
    fixture.install_ok();
    assert_eq!(fixture.lock().configurations, configuration);
    assert_eq!(fixture.hooks(), hooks);
}

pub(super) fn add_root_for_review(fixture: &Fixture, name: &str) {
    add_root(fixture, name, Some(false));
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-009#UNINSTALL-CLOSURE"
)]
fn configured_uninstall_owner_removes_requires_record_and_selected_closure() {
    let fixture = Fixture::new(true);
    let unrelated = "oracle-unrelated";
    leaf(&fixture.registry, unrelated, "UNRELATED_MARKER");
    add_root(&fixture, unrelated, None);
    fixture.install_ok();
    assert!(fixture.static_boot().contains(DRIVER_MARKER));
    let payload = fixture.slot(unrelated).join("payload.txt");
    let before = fs::read(&payload).unwrap();
    let output = uninstall(&fixture, DRIVER);
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest = Manifest::read(fixture.project.join("vibe.toml")).unwrap();
    assert!(
        !manifest
            .requires
            .iter_pkgrefs()
            .any(|(_, name)| name == DRIVER)
    );
    assert!(
        !manifest
            .requires
            .configurations
            .contains_key(&coordinate(DRIVER))
    );
    let lock = fixture.lock();
    assert!(!lock.configurations.contains_key(&coordinate(DRIVER)));
    let names: BTreeSet<_> = lock.packages.iter().map(|pkg| pkg.name.as_str()).collect();
    assert_eq!(names, BTreeSet::from([unrelated]));
    for name in [DRIVER, BASE, EXTRA] {
        assert!(!fixture.slot(name).exists(), "slot still present: {name}");
    }
    assert_eq!(fs::read(payload).unwrap(), before);
    let boot: String = [common::static_md_rel(), common::static_xml_rel()]
        .iter()
        .filter_map(|path| fs::read_to_string(fixture.project.join(path)).ok())
        .collect();
    for marker in [DRIVER_MARKER, BASE_MARKER, EXTRA_MARKER] {
        assert!(
            !boot.contains(marker),
            "static boot still contains {marker}"
        );
    }
    fixture.install_ok();
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-009#UNINSTALL-CLOSURE"
)]
fn configured_uninstall_selected_dependency_refuses_naming_owner_and_feature() {
    let fixture = Fixture::new(true);
    fixture.install_ok();
    let lock = fs::read(fixture.project.join("vibe.lock")).unwrap();
    let manifest = fs::read(fixture.project.join("vibe.toml")).unwrap();
    let boot = fixture.static_boot();
    let output = uninstall(&fixture, EXTRA);
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(1), "{diagnostic}");
    assert!(
        diagnostic.contains("is selected by configured package `org.vibevm/oracle-driver`"),
        "{diagnostic}"
    );
    assert!(diagnostic.contains("(feature `enabled`)"), "{diagnostic}");
    let envelope: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(
        envelope["error"]
            .as_str()
            .unwrap()
            .contains("[requires.packages.\"org.vibevm/oracle-driver\".configuration]"),
        "{diagnostic}"
    );
    assert_eq!(fs::read(fixture.project.join("vibe.lock")).unwrap(), lock);
    assert_eq!(
        fs::read(fixture.project.join("vibe.toml")).unwrap(),
        manifest
    );
    assert_eq!(fixture.static_boot(), boot);
    assert!(fixture.slot(EXTRA).exists());
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-009#UNINSTALL-CLOSURE"
)]
fn configured_uninstall_selected_dependency_declared_root_is_retained() {
    let fixture = Fixture::new(true);
    add_root(&fixture, EXTRA, None);
    fixture.install_ok();
    let configuration = fixture.lock().configurations;
    let output = uninstall(&fixture, EXTRA);
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest = Manifest::read(fixture.project.join("vibe.toml")).unwrap();
    assert!(
        !manifest
            .requires
            .iter_pkgrefs()
            .any(|(_, name)| name == EXTRA)
    );
    assert!(fixture.slot(EXTRA).exists());
    let lock = fixture.lock();
    assert!(
        lock.find(&vibe_core::Group::parse(GROUP).unwrap(), EXTRA)
            .is_some()
    );
    assert_eq!(lock.configurations, configuration);
}
