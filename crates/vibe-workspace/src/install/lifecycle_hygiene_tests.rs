use super::*;
use std::fs;
use vibe_core::{ContentHash, Group, PackageKind};

fn make_pkg(dir: &Path) -> ResolvedDep {
    let pkg_dir = dir.join("pkg-src");
    fs::create_dir_all(&pkg_dir).unwrap();
    let manifest_text =
        "[package]\nname = \"alpha\"\ngroup = \"org.demo\"\nkind = \"flow\"\nversion = \"1.0.0\"\n";
    fs::write(pkg_dir.join("vibe.toml"), manifest_text).unwrap();
    fs::write(pkg_dir.join("README.md"), "# alpha\n").unwrap();
    ResolvedDep {
        kind: PackageKind::Flow,
        group: Group::parse("org.demo").unwrap(),
        name: "alpha".into(),
        version: "1.0.0".parse().unwrap(),
        content_dir: pkg_dir,
        source_hash: Some(ContentHash::parse(&format!("sha256:{}", "d".repeat(64))).unwrap()),
        embedded_sources: Vec::new(),
        manifest: vibe_core::manifest::Manifest::parse_str(manifest_text).unwrap(),
        requires: Vec::new(),
        admitted_by: None,
        via_override: None,
        source_mutable: false,
        in_place_changed: None,
        configuration: None,
    }
}

#[test]
fn apply_writes_root_hygiene_dotfiles_at_vibedeps_root_never_inside_slots() {
    let tmp = tempfile::tempdir().unwrap();
    let ws_dir = tmp.path().join("ws");
    fs::create_dir_all(ws_dir.join(vibe_core::layout::current_boot_dir())).unwrap();
    fs::write(
        ws_dir.join("vibe.toml"),
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n",
    )
    .unwrap();
    let ws = Workspace::load(&ws_dir).unwrap();
    let dep = make_pkg(tmp.path());

    let mut outcome = apply_resolution_with_spec_format_and_slot_lifecycle_traced(
        &ws,
        std::slice::from_ref(&dep),
        SlotIntegrity::Verify,
        SpecFormat::Mixed,
        None,
        SlotLifecycleMode::None,
        None,
    )
    .unwrap();
    outcome.commit();

    let deps_root = ws_dir.join(vibe_core::layout::current_vibedeps_root());
    assert_eq!(
        fs::read_to_string(deps_root.join(".gitattributes")).unwrap(),
        vibedeps::GITATTRIBUTES_CONTENT
    );
    assert_eq!(
        fs::read_to_string(deps_root.join(".editorconfig")).unwrap(),
        vibedeps::EDITORCONFIG_CONTENT
    );
    let gitignore = fs::read_to_string(deps_root.join(".gitignore")).unwrap();
    assert!(gitignore.contains("**/target/"), "{gitignore}");
    assert!(gitignore.contains("**/node_modules/"), "{gitignore}");

    let slot = vibedeps::slot_abs_path(&ws_dir, &dep.group, &dep.name, &dep.version);
    for name in vibedeps::MANAGED_HYGIENE_DOTFILES {
        assert!(
            !slot.join(name).exists(),
            "hygiene dotfile `{name}` must never be placed inside a version slot"
        );
    }
}

#[test]
fn apply_respects_gitignore_deps_manifest_policy() {
    let tmp = tempfile::tempdir().unwrap();
    let ws_dir = tmp.path().join("ws");
    fs::create_dir_all(ws_dir.join(vibe_core::layout::current_boot_dir())).unwrap();
    fs::write(
        ws_dir.join("vibe.toml"),
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n\n[install]\ngitignore_deps = true\n",
    )
    .unwrap();
    let ws = Workspace::load(&ws_dir).unwrap();
    let dep = make_pkg(tmp.path());

    let mut outcome = apply_resolution_with_spec_format_and_slot_lifecycle_traced(
        &ws,
        std::slice::from_ref(&dep),
        SlotIntegrity::Verify,
        SpecFormat::Mixed,
        None,
        SlotLifecycleMode::None,
        None,
    )
    .unwrap();
    outcome.commit();

    let root_gitignore = fs::read_to_string(ws_dir.join(".gitignore")).unwrap();
    let expected = format!(
        "/{}/",
        vibe_core::machine_json_path(&vibe_core::layout::current_vibedeps_root())
    );
    assert!(
        root_gitignore.lines().any(|line| line.trim() == expected),
        "expected `{expected}` in root .gitignore:\n{root_gitignore}"
    );
}
