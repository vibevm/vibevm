use tempfile::TempDir;
use vibe_core::manifest::SpecFormat;
use vibe_workspace::tree::{build_tree_bound, model::SCHEMA_VERSION};

fn bare_project(pin: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(vibe_core::layout::current_boot_dir())).unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        format!("[project]\nname = \"lane\"\nversion = \"0.1.0\"\n{pin}"),
    )
    .unwrap();
    dir
}

#[test]
fn bare_project_builds_a_schema_v1_tree() {
    let dir = bare_project("spec_format = \"markdown\"\n");
    let tree = build_tree_bound(dir.path(), SpecFormat::Markdown).unwrap();
    assert_eq!(tree.schema_version, SCHEMA_VERSION);
    assert_eq!(SCHEMA_VERSION, 1);
    assert!(tree.packages.is_empty());
    assert_eq!(tree.boot.static_lane_name, vibe_core::layout::STATIC_MD);
    assert_eq!(
        serde_json::to_value(&tree).unwrap()["schema_version"],
        serde_json::json!(1)
    );
}

#[test]
fn xml_pinned_bare_project_names_static_xml() {
    let dir = bare_project("spec_format = \"xml\"\n");
    let tree = build_tree_bound(dir.path(), SpecFormat::Xml).unwrap();
    assert_eq!(tree.boot.static_lane_name, vibe_core::layout::STATIC_XML);
}
