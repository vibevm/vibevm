mod common;

use common::library::LibraryProject;
use common::wire::{conforms, documents};
use vibe_wire::generated::list_report::ListReport;

#[test]
fn library_project_list_conforms() {
    let project = LibraryProject::new();
    project.install_wal();
    let stdout = project.run(&["list", "--path", project.path(), "--offline"]);
    let docs = documents(&stdout);
    let [report] = docs.as_slice() else {
        panic!("expected one list document, got {}: {stdout}", docs.len());
    };
    conforms::<ListReport>(report);
    assert_eq!(report["packages"][0]["bridge"], false);
}
