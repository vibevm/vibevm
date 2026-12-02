//! Dialect rows count for no source policy (PROP-081 #DIALECT-ROW-DOES-NOT-CLASSIFY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY");

use super::*;
use std::fs;

const DIALECT: &str = "media='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\n";
const PROJECT: &str = "[project]\ngroup='org.example'\nname='host'\nversion='1.0.0'\n";
const PACKAGE: &str = "[package]\nname='demo'\ngroup='org.example'\nkind='flow'\nversion='1.0.0'\n";

fn mode_of(manifest: &str) -> PackageSourceMode {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("vibe.toml"), manifest).unwrap();
    observe_package_policy(root.path()).unwrap().mode()
}

#[test]
fn dialect_rows_alone_give_the_policy_of_an_absent_list() {
    let docs = "directory='docs'\nmedia='text/markdown'\ninterpretation='commonmark'\nrole='documentation'\nloading='scan'\n";
    assert_eq!(
        mode_of(&format!(
            "{PROJECT}[[project.sources]]\ndirectory='openspec'\n{DIALECT}mount='openspec'\n"
        )),
        PackageSourceMode::Legacy
    );
    assert_eq!(
        mode_of(&format!(
            "{PROJECT}[[project.sources]]\ndirectory='openspec'\n{DIALECT}mount='openspec'\n[[project.sources]]\n{docs}"
        )),
        PackageSourceMode::Explicit
    );
    assert_eq!(
        mode_of(&format!(
            "{PACKAGE}[[package.sources]]\ndirectory='.'\n{DIALECT}mount='openspec'\n"
        )),
        PackageSourceMode::Legacy
    );
    assert_eq!(
        mode_of(&format!(
            "{PACKAGE}source_exports=[]\n[[package.sources]]\ndirectory='openspec'\n{DIALECT}mount='openspec'\n"
        )),
        PackageSourceMode::ExplicitEmpty
    );
    assert_eq!(
        mode_of(&format!(
            "{PACKAGE}[[package.sources]]\ndirectory='openspec'\n{DIALECT}mount='openspec'\n[[package.sources]]\n{docs}"
        )),
        PackageSourceMode::Explicit
    );
}

#[test]
fn the_host_inventory_enters_no_dialect_scope_and_no_mount_directory() {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        format!(
            "{PROJECT}[[project.sources]]\ndirectory='.'\n{DIALECT}mount='openspec'\n[[project.sources]]\ndirectory='vibevm/vibespecs'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n"
        ),
    )
    .unwrap();
    let empty = "<spec xmlns=\"https://vibevm.org/spec/1\"/>";
    for dir in [
        "vibevm/vibespecs/common",
        "vibevm/vibespecs/openspec",
        "specs/session",
    ] {
        fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    fs::write(root.path().join("vibevm/vibespecs/common/A.xml"), empty).unwrap();
    fs::write(
        root.path().join("vibevm/vibespecs/openspec/session.xml"),
        empty,
    )
    .unwrap();
    fs::write(
        root.path().join("vibevm/vibespecs/openspec/LOWERED.toml"),
        "schema = 1\n",
    )
    .unwrap();
    fs::write(root.path().join("specs/session/spec.md"), "# Session\n").unwrap();
    let policy = observe_package_policy(root.path()).unwrap();
    assert_eq!(policy.mode(), PackageSourceMode::Explicit);
    let captured = policy.capture_host_inventory("org.example/host").unwrap();
    let paths: Vec<&str> = captured
        .resources()
        .iter()
        .map(CapturedHostResource::relative)
        .collect();
    assert_eq!(paths, vec!["vibevm/vibespecs/common/A.xml"]);
    policy.recheck_host_inventory(&captured).unwrap();
}
