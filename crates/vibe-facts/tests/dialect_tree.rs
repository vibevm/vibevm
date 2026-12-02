//! The host walker of a dialect row (PROP-081 #DIALECT-SOURCE-TREE, #EDITION-AREA).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE");

use std::fs;
use std::path::Path;

use vibe_dialect::AreaPath;
use vibe_facts::capture_dialect_tree;

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn paths(tree: &vibe_dialect::SourceTree) -> Vec<&str> {
    tree.files.iter().map(|file| file.path.as_str()).collect()
}

#[test]
fn the_tree_holds_the_area_files_of_the_declared_directory() {
    let root = tempfile::tempdir().unwrap();
    for path in [
        "openspec/specs/session/spec.md",
        "openspec/project.md",
        "openspec/node_modules/x/README.md",
        "openspec/.git/config",
        "README.md",
    ] {
        write(root.path(), path, path);
    }
    let tree = capture_dialect_tree(root.path(), "openspec", &[AreaPath::All], &[]).unwrap();
    assert_eq!(paths(&tree), ["project.md", "specs/session/spec.md"]);
    assert_eq!(
        tree.files[1].bytes,
        b"openspec/specs/session/spec.md".to_vec()
    );
    let absent = capture_dialect_tree(root.path(), "missing", &[AreaPath::All], &[]).unwrap();
    assert!(absent.files.is_empty());
}

#[test]
fn the_project_root_is_read_through_the_area_only() {
    let root = tempfile::tempdir().unwrap();
    for path in [
        "specs/007-x/spec.md",
        ".specify/memory/constitution.md",
        ".specify/templates/t.md",
        "src/main.rs",
        "target/debug/x",
        "vibevm/vibespecs/speckit/LOWERED.toml",
    ] {
        write(root.path(), path, path);
    }
    let area = [
        AreaPath::Under("specs"),
        AreaPath::File(".specify/memory/constitution.md"),
    ];
    let tree = capture_dialect_tree(root.path(), ".", &area, &[]).unwrap();
    assert_eq!(
        paths(&tree),
        [".specify/memory/constitution.md", "specs/007-x/spec.md"]
    );
}

#[test]
fn mount_directories_are_never_entered() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "vibevm/vibespecs/openspec/session.xml", "x");
    write(root.path(), "vibevm/vibespecs/specs/a/spec.md", "a");
    let package: vibe_core::manifest::PackageMeta = toml::from_str(
        "name = 'demo'\ngroup = 'org.example'\nkind = 'flow'\nversion = '1.0.0'\n[[sources]]\ndirectory = 'vibevm/vibespecs'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n",
    )
    .unwrap();
    let rows = package.sources.unwrap();
    let tree =
        capture_dialect_tree(root.path(), "vibevm/vibespecs", &[AreaPath::All], &rows).unwrap();
    assert_eq!(paths(&tree), ["specs/a/spec.md"]);
}

#[cfg(unix)]
#[test]
fn a_link_inside_the_declared_directory_is_left_out() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "secret.md", "secret bytes");
    write(outside.path(), "tree/deep.md", "deep secret");
    write(root.path(), "docs/specs/kept.md", "kept");
    std::os::unix::fs::symlink(
        outside.path().join("secret.md"),
        root.path().join("docs/specs/secret.md"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        root.path().join("docs/specs/kept.md"),
        root.path().join("docs/specs/again.md"),
    )
    .unwrap();
    std::os::unix::fs::symlink(outside.path().join("tree"), root.path().join("docs/linked"))
        .unwrap();
    let tree = capture_dialect_tree(root.path(), "docs", &[AreaPath::All], &[]).unwrap();
    assert_eq!(paths(&tree), ["specs/kept.md"]);
    assert_eq!(tree.files[0].bytes, b"kept".to_vec());
}
